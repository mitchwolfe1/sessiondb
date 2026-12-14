use super::{
    client, fixture,
    support::{self, Server, Services, cli},
};
use serde_json::{Value, json};
use sessiondb_types::{ListOptions, SourceFile};
use sqlx::{Connection, sqlite::SqliteConnectOptions};
use std::{fs, path::Path, process::Stdio, time::Duration};
use tokio::io::{AsyncBufReadExt, BufReader};
use uuid::Uuid;

async fn run(server: &Server, root: &Path, args: &[&str]) -> Value {
    let mut flags = vec!["--json"];
    flags.extend_from_slice(args);
    let output = cli(server, root, &flags).await;
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn codex(cwd: &str, text: &str) -> String {
    format!(
        "{}\n{}\n",
        json!({"type":"session_meta","payload":{"id":Uuid::new_v4(),"cwd":cwd}}),
        json!({"type":"response_item","payload":{"type":"message","id":"m","role":"user","content":[{"type":"input_text","text":text}]}})
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires Docker and cargo build --workspace; uses isolated synthetic services"]
async fn excludes_launch_directories_on_backfill_live_edits_and_saved_retries() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let services = Services::start().await;
    let server = Server::start(root, &services).await;
    let pool = sqlx::PgPool::connect(&services.database_url("postgres"))
        .await
        .unwrap();
    fs::write(
        root.join("client.toml"),
        "[sync]\nauto_update=false\nupload_concurrency=1\nreconcile_interval_seconds=1\n",
    )
    .unwrap();
    let mut sources = Vec::new();
    for harness in ["codex", "claude", "pi"] {
        let store = root.join(harness);
        fs::create_dir(&store).unwrap();
        let response = run(
            &server,
            root,
            &[
                "sources",
                "add",
                "--harness",
                harness,
                "--root",
                store.to_str().unwrap(),
            ],
        )
        .await;
        sources.push(response[0]["id"].as_str().unwrap().parse::<Uuid>().unwrap());
    }
    let agy_app = root.join("antigravity-app");
    let agy_brain = agy_app.join("brain");
    fs::create_dir_all(&agy_brain).unwrap();
    let agy_source: Uuid = run(
        &server,
        root,
        &[
            "sources",
            "add",
            "--harness",
            "antigravity",
            "--root",
            agy_brain.to_str().unwrap(),
        ],
    )
    .await[0]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let store = root.join("codex");
    let old = codex("/personal", "already shared");
    fs::write(store.join("old.jsonl"), &old).unwrap();
    run(&server, root, &["sync"]).await;

    // Let one eligible upload go in flight while the rest of its backfill waits.
    let public = codex("/personal-work", "ordinary public operation");
    fs::write(store.join("a-public.jsonl"), &public).unwrap();
    let queued_private = codex("/personal/nested", "private queued content");
    fs::write(store.join("b-queued.jsonl"), &queued_private).unwrap();
    fs::write(
        store.join("c-offline.jsonl"),
        codex("/customer", "held offline copy"),
    )
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE source_files IN SHARE MODE")
        .execute(&mut *tx)
        .await
        .unwrap();
    let child = support::cli_command(&server, root, &["sync"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_locks WHERE relation='source_files'::regclass AND NOT granted)").fetch_one(&pool).await.unwrap();
            if waiting {break}
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    }).await.expect("first backfill upload did not reach the server");
    let rules = run(
        &server,
        root,
        &["sync", "exclude", "/personal", "/customer", "/personal"],
    )
    .await;
    assert_eq!(rules["exclude_dirs"], json!(["/customer", "/personal"]));
    assert_eq!(run(&server, root, &["sync", "exclude"]).await, rules);
    tx.commit().await.unwrap();
    let interrupted = child.wait_with_output().await.unwrap();
    assert!(!interrupted.status.success());
    assert!(String::from_utf8_lossy(&interrupted.stderr).contains("exclusions changed"));
    assert_eq!(
        run(&server, root, &["sync", "status"]).await["pending_files"],
        2
    );

    // The retry must inspect the SAVED bytes. The live file has been replaced
    // by a public session. The accepted original receives a private append.
    fs::remove_file(store.join("c-offline.jsonl")).unwrap();
    let public_rewrite = codex("/work", "public replacement");
    fs::write(store.join("b-queued.jsonl"), &public_rewrite).unwrap();
    fs::write(
        store.join("old.jsonl"),
        format!(
            "{old}{}\n",
            json!({"type":"event_msg","payload":{"type":"task_started"}})
        ),
    )
    .unwrap();
    fs::write(
        store.join("hidden.jsonl"),
        codex("/customer", "confidential"),
    )
    .unwrap();
    fs::create_dir(store.join(".sessiondb-private")).unwrap();
    fs::write(
        store.join(".sessiondb-private/child.jsonl"),
        codex("/work", "private child"),
    )
    .unwrap();
    let refused = cli(
        &server,
        root,
        &[
            "sources",
            "add",
            "--harness",
            "codex",
            "--root",
            store.join(".sessiondb-private").to_str().unwrap(),
        ],
    )
    .await;
    assert!(!refused.status.success());

    for (harness, name) in [
        ("claude", "claude/fragments-tools.jsonl"),
        ("pi", "pi/home-tools.jsonl"),
    ] {
        let store = root.join(harness);
        let bytes = String::from_utf8(fixture(name)).unwrap();
        fs::write(
            store.join("hidden.jsonl"),
            bytes.replace("/home/ada", "/personal/deep"),
        )
        .unwrap();
        fs::write(
            store.join("public.jsonl"),
            bytes.replace("/home/ada", "/personal-work"),
        )
        .unwrap();
    }
    let claude = root.join("claude/later.jsonl");
    fs::write(&claude, format!("{}\n",json!({"type":"file-history-snapshot","messageId":"snapshot","snapshot":{},"isSnapshotUpdate":false}))).unwrap();
    // Antigravity resolves launch directories from sibling conversation_summaries.db
    // and collects only transcript_full.jsonl, ignoring compact logs and chunks.
    let agy_bytes = fixture("antigravity/tools-compaction.jsonl");
    for conv in ["agy-public", "agy-hidden", "agy-later"] {
        let logs = agy_brain.join(conv).join(".system_generated/logs");
        fs::create_dir_all(logs.join("chunks/transcript_full")).unwrap();
        fs::write(logs.join("transcript_full.jsonl"), &agy_bytes).unwrap();
        fs::write(logs.join("transcript.jsonl"), &agy_bytes).unwrap();
        fs::write(
            logs.join("chunks/transcript_full/00000000.jsonl"),
            &agy_bytes,
        )
        .unwrap();
    }
    let agy_db = agy_app.join("conversation_summaries.db");
    let mut agy_conn = sqlx::SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&agy_db)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    sqlx::query(
        "CREATE TABLE conversation_summaries (conversation_id text PRIMARY KEY, workspace_uris text NOT NULL)",
    )
    .execute(&mut agy_conn)
    .await
    .unwrap();
    for (id, uris) in [
        ("agy-public", r#"["file:///personal-work"]"#),
        ("agy-hidden", r#"["file:///personal/deep"]"#),
    ] {
        sqlx::query(
            "INSERT INTO conversation_summaries(conversation_id, workspace_uris) VALUES(?, ?)",
        )
        .bind(id)
        .bind(uris)
        .execute(&mut agy_conn)
        .await
        .unwrap();
    }
    let result = run(&server, root, &["sync"]).await;
    assert_eq!(result["sources"][0]["withheld_pending_files"], 2);
    assert_eq!(result["sources"][1]["unknown_launch_directory_files"], 1);
    assert_eq!(result["sources"][3]["excluded_files"], 1);
    assert_eq!(result["sources"][3]["unknown_launch_directory_files"], 1);
    assert_eq!(
        run(&server, root, &["sync", "status"]).await["pending_files"],
        1
    );
    let reader = client(&server);
    let files = |id| {
        let reader = reader.clone();
        async move {
            reader
                .source_files(id, &ListOptions::default())
                .await
                .unwrap()
                .data
        }
    };
    for (query, visible) in [
        (r#""private queued content""#, false),
        (r#""private child""#, false),
        (r#""public replacement""#, true),
    ] {
        let matches = reader.search(&super::keywords(query)).await.unwrap();
        assert_eq!(!matches.data.is_empty(), visible, "{query}");
    }
    let accepted = files(sources[0]).await;
    assert_eq!(accepted.len(), 3);
    for (name, bytes) in [
        ("old.jsonl", &old),
        ("a-public.jsonl", &public),
        ("b-queued.jsonl", &public_rewrite),
    ] {
        let file = accepted.iter().find(|f| f.path == name).unwrap();
        let mut native = Vec::new();
        reader
            .original_to(sources[0], file.id, None, &mut native)
            .await
            .unwrap();
        assert_eq!(&native, bytes.as_bytes());
    }
    for source in &sources[1..] {
        let files = files(*source).await;
        assert_eq!(
            files
                .iter()
                .map(|f: &SourceFile| &f.path)
                .collect::<Vec<_>>(),
            ["public.jsonl"]
        );
    }
    assert_eq!(
        files(agy_source)
            .await
            .iter()
            .map(|f: &SourceFile| f.path.as_str())
            .collect::<Vec<_>>(),
        ["agy-public/.system_generated/logs/transcript_full.jsonl"]
    );
    sqlx::query("INSERT INTO conversation_summaries(conversation_id, workspace_uris) VALUES(?, ?)")
        .bind("agy-later")
        .bind(r#"["file:///work"]"#)
        .execute(&mut agy_conn)
        .await
        .unwrap();
    agy_conn.close().await.unwrap();
    fs::write(
        &claude,
        String::from_utf8(fixture("claude/fragments-tools.jsonl"))
            .unwrap()
            .replace("/home/ada", "/work"),
    )
    .unwrap();
    assert_eq!(
        run(&server, root, &["sync", "include", "/customer"]).await["exclude_dirs"],
        json!(["/personal"])
    );
    run(&server, root, &["sync"]).await;
    assert!(
        files(sources[0])
            .await
            .iter()
            .any(|f| f.path == "hidden.jsonl")
    );
    assert!(
        files(sources[1])
            .await
            .iter()
            .any(|f| f.path == "later.jsonl")
    );
    assert!(
        files(sources[1])
            .await
            .iter()
            .all(|f| f.path != "hidden.jsonl")
    );
    let mut agy_paths: Vec<_> = files(agy_source)
        .await
        .into_iter()
        .map(|f| f.path)
        .collect();
    agy_paths.sort();
    assert_eq!(
        agy_paths,
        [
            "agy-later/.system_generated/logs/transcript_full.jsonl",
            "agy-public/.system_generated/logs/transcript_full.jsonl",
        ]
    );

    // The same running watcher must backfill a previously skipped file when
    // its exclusion is removed, and continue pruning the private native tree.
    let mut watcher = support::cli_command(&server, root, &["--json", "sync", "--watch"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut passes = BufReader::new(watcher.stdout.take().unwrap()).lines();
    let read_pass = |line: String| -> Value { serde_json::from_str(&line).unwrap() };
    let first = tokio::time::timeout(Duration::from_secs(10), passes.next_line())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(read_pass(first)["sources"][0]["accepted_files"], 0);
    run(&server, root, &["sync", "include", "/personal"]).await;
    tokio::time::timeout(Duration::from_secs(12), async {
        while let Some(line) = passes.next_line().await.unwrap() {
            if read_pass(line)["sources"][0]["accepted_files"]
                .as_u64()
                .unwrap_or(0)
                > 0
            {
                return;
            }
        }
        panic!("watch exited before backfilling");
    })
    .await
    .unwrap();
    watcher.kill().await.unwrap();
    let accepted = files(sources[0]).await;
    assert_eq!(accepted.len(), 5);
    assert!(accepted.iter().any(|f| f.path == "c-offline.jsonl"));
    assert_eq!(
        run(&server, root, &["sync", "status"]).await["pending_files"],
        0
    );
    assert!(
        accepted
            .iter()
            .all(|f| !f.path.contains(".sessiondb-private"))
    );
    assert!(
        files(sources[1])
            .await
            .iter()
            .any(|f| f.path == "hidden.jsonl")
    );
    assert!(
        files(agy_source)
            .await
            .iter()
            .any(|f| f.path == "agy-hidden/.system_generated/logs/transcript_full.jsonl")
    );
}
