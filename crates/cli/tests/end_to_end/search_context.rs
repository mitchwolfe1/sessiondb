use super::{ingest, keywords, message, session, source, status, wait_ready};
use crate::support::{Server, cli_command};
use serde_json::json;
use sessiondb_client::Client;
use sessiondb_types::*;
use std::{collections::HashSet, path::Path};
use uuid::Uuid;

const DEVICE: &str = "context-fixture";
const CURRENT: &str = "named-thread";

fn instruction(body: &str) -> String {
    format!("# AGENTS.md instructions for /fixture\n\n<INSTRUCTIONS>\n{body}\n</INSTRUCTIONS>")
}

pub(super) async fn verify(server: &Server, api: &Client, root: &Path, profile: Uuid) {
    let codex = source(api, Harness::Codex, DEVICE).await;
    let pi = source(api, Harness::Pi, DEVICE).await;
    let other = source(api, Harness::Codex, "context-other").await;
    let member: MemberHandle = "fixture".parse().unwrap();
    api.set_source_member(
        codex.id,
        &SourceMemberUpdate {
            member: member.clone(),
            expected_member: None,
        },
    )
    .await
    .unwrap();
    let current = session(CURRENT, "find scopemarker", "currently working");
    let live = ingest(api, codex.id, "live.jsonl", current.clone(), None)
        .await
        .session_ids[0];
    let prior = ingest(
        api,
        codex.id,
        "prior.jsonl",
        session("prior", "scopemarker", "previous finding"),
        None,
    )
    .await
    .session_ids[0];
    let injected = ingest(
        api,
        codex.id,
        "instructions.jsonl",
        session(
            "instructions",
            &instruction("scopemarker scopemarker instrmarker falcon"),
            "replymarker unrelated",
        ),
        None,
    )
    .await
    .session_ids[0];
    // Another harness uses the exact same opaque ID.
    let pi_data = format!(
        "{}\n{}\n",
        json!({"type":"session","version":3,"id":CURRENT,"cwd":"/fixture"}),
        json!({"type":"message","id":"u1","parentId":null,"message":{"role":"user","content":[{"type":"text","text":"scopemarker pi"}],"timestamp":123456}})
    );
    let other_harness = ingest(api, pi.id, "pi.jsonl", pi_data.into_bytes(), None)
        .await
        .session_ids[0];
    let divergent = ingest(
        api,
        other.id,
        "other.jsonl",
        session(CURRENT, "scopemarker remote", "different work"),
        None,
    )
    .await
    .session_ids[0];
    assert_ne!(live, divergent);
    let copy = ingest(api, other.id, "copy.jsonl", current, None)
        .await
        .session_ids[0];
    assert_eq!(copy, live);
    wait_ready(api, profile).await;

    let context = SearchContext {
        current_harness: Harness::Codex,
        current_native_session_id: CURRENT.into(),
        current_device_label: Some(DEVICE.into()),
        current_member: Some(member),
    };
    let mut request = keywords("scopemarker");
    request.filters.device_label = Some(DEVICE.into());
    request.filters.roles = vec![Role::User];
    request.limit = Some(20);
    for mode in [
        SearchMode::Keyword,
        SearchMode::Semantic,
        SearchMode::Hybrid,
    ] {
        request.mode = mode;
        let hits = api.search_from(&request, Some(&context)).await.unwrap();
        assert_eq!(hits.coverage.keyword_ready_messages, 3);
        if mode != SearchMode::Keyword {
            assert_eq!(hits.coverage.embedding_eligible_passages, 3);
            assert_eq!(hits.coverage.embedded_passages, 3);
        }
        assert_eq!(
            hits.data
                .iter()
                .map(|h| h.session_id)
                .collect::<HashSet<_>>(),
            HashSet::from([prior, other_harness, injected])
        );
        assert_eq!(hits.data.last().unwrap().origin, Origin::Harness);
        request.filters.origins = vec![Origin::Harness];
        let audit = api.search_from(&request, Some(&context)).await.unwrap();
        assert_eq!(audit.data.len(), 1);
        assert_eq!(audit.data[0].session_id, injected);
        assert_eq!(audit.coverage.keyword_ready_messages, 1);
        request.filters.origins.clear();
    }
    request.filters.roles.clear();
    let mixed = api.search_from(&request, Some(&context)).await.unwrap();
    // Splitting mixed origins for scoring must not double-count the physical segment.
    assert_eq!(mixed.coverage.embedded_passages, 3);
    request.mode = SearchMode::Keyword;
    request.query = "instrmarker AND replymarker".into();
    assert!(api.search(&request).await.unwrap().data.is_empty());

    request.query = "scopemarker".into();
    request.filters.device_label = None;
    let hits = api.search_from(&request, Some(&context)).await.unwrap();
    assert!(hits.data.iter().any(|h| h.session_id == divergent));
    assert!(hits.data.iter().all(|h| h.session_id != live));
    let copy_context = SearchContext {
        current_device_label: Some("context-other".into()),
        current_member: None,
        ..context.clone()
    };
    let hits = api
        .search_from(&request, Some(&copy_context))
        .await
        .unwrap();
    assert!(
        hits.data
            .iter()
            .all(|h| h.session_id != live && h.session_id != divergent)
    );
    let wrong_owner = SearchContext {
        current_member: Some("colleague".parse().unwrap()),
        ..context.clone()
    };
    assert!(
        api.search_from(&request, Some(&wrong_owner))
            .await
            .unwrap()
            .data
            .iter()
            .any(|h| h.session_id == live)
    );

    request.limit = Some(1);
    request.cursor = api
        .search_from(&request, Some(&context))
        .await
        .unwrap()
        .next_cursor;
    assert!(request.cursor.is_some());
    assert!(
        api.search_from(&request, Some(&context))
            .await
            .unwrap()
            .data
            .iter()
            .all(|h| h.session_id != live)
    );
    status(api.search(&request).await.unwrap_err(), 400);
    request.filters.origins = vec![Origin::NativeUser];
    status(
        api.search_from(&request, Some(&context)).await.unwrap_err(),
        400,
    );

    let claude = source(api, Harness::Claude, DEVICE).await;
    let claude_data = format!(
        "{}\n",
        json!({
            "type": "user", "uuid": Uuid::new_v4(), "parentUuid": null, "sessionId": CURRENT,
            "cwd": "/fixture", "message": {"role":"user", "content":"scopemarker Claude"}
        })
    );
    let claude_live = ingest(
        api,
        claude.id,
        "claude.jsonl",
        claude_data.into_bytes(),
        None,
    )
    .await
    .session_ids[0];
    let antigravity = source(api, Harness::Antigravity, DEVICE).await;
    let agy_data = format!(
        "{}\n",
        json!({
            "step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT",
            "status": "DONE", "created_at": "2026-11-16T12:00:00Z",
            "content": "<USER_REQUEST>\nscopemarker Antigravity\n</USER_REQUEST>"
        })
    );
    let agy_live = ingest(
        api,
        antigravity.id,
        &format!("{CURRENT}/.system_generated/logs/transcript_full.jsonl"),
        agy_data.into_bytes(),
        None,
    )
    .await
    .session_ids[0];
    // Normal CLI invocations, including nested harnesses and deliberate audits.
    for (vars, flags, hidden) in [
        (vec!["CODEX_THREAD_ID"], vec![], Some(live)),
        (vec!["PI_SESSION_ID"], vec![], Some(other_harness)),
        (vec!["CLAUDE_CODE_SESSION_ID"], vec![], Some(claude_live)),
        (vec!["ANTIGRAVITY_CONVERSATION_ID"], vec![], Some(agy_live)),
        (vec!["PI_SESSION_ID", "CODEX_THREAD_ID"], vec![], None),
        (
            vec!["ANTIGRAVITY_CONVERSATION_ID", "CODEX_THREAD_ID"],
            vec![],
            None,
        ),
        (vec!["CODEX_THREAD_ID"], vec!["--include-current"], None),
        (
            vec!["ANTIGRAVITY_CONVERSATION_ID"],
            vec!["--include-current"],
            None,
        ),
        (vec![], vec![], None),
    ] {
        let mut cmd = cli_command(
            server,
            root,
            &[
                "search",
                "scopemarker",
                "--json",
                "--device",
                DEVICE,
                "--limit",
                "20",
            ],
        );
        for key in vars {
            cmd.env(key, CURRENT);
        }
        let output = cmd.args(flags).output().await.unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let hits: SearchResponse = serde_json::from_slice(&output.stdout).unwrap();
        let ids = hits
            .data
            .iter()
            .map(|h| h.session_id)
            .collect::<HashSet<_>>();
        let mut expected =
            HashSet::from([prior, injected, other_harness, claude_live, agy_live, live]);
        if let Some(id) = hidden {
            expected.remove(&id);
        }
        assert_eq!(ids, expected);
    }
    let audit = cli_command(
        server,
        root,
        &[
            "search",
            "scopemarker",
            "--json",
            "--origin",
            "harness",
            "--device",
            DEVICE,
        ],
    )
    .output()
    .await
    .unwrap();
    assert!(audit.status.success());
    let hits: SearchResponse = serde_json::from_slice(&audit.stdout).unwrap();
    assert_eq!(hits.data.len(), 1);
    assert_eq!(hits.data[0].origin, Origin::Harness);

    for params in [
        "current_harness=codex",
        "current_native_session_id=x",
        "current_member=member",
        "current_harness=pi&current_native_session_id=",
    ] {
        let response = reqwest::Client::new()
            .post(format!("{}/v1/search?{params}", server.url))
            .bearer_auth(&server.api_key)
            .json(&keywords("scopemarker"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400);
    }
    let cli_home = tempfile::tempdir().unwrap();
    std::fs::write(
        cli_home.path().join("client.toml"),
        format!(
            "device_label = \"{DEVICE}\"\n[members]\n\"{}/\" = \"fixture\"\n",
            &server.url
        ),
    )
    .unwrap();
    let cli = cli_command(
        server,
        cli_home.path(),
        &["search", "scopemarker", "--json", "--limit", "20"],
    )
    .env("CODEX_THREAD_ID", CURRENT)
    .output()
    .await
    .unwrap();
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let hits: SearchResponse = serde_json::from_slice(&cli.stdout).unwrap();
    assert!(hits.data.iter().all(|h| h.session_id != live));
    assert!(hits.data.iter().any(|h| h.session_id == divergent));
    verify_candidate_limits(api, profile).await;
}

async fn verify_candidate_limits(api: &Client, profile: Uuid) {
    let store = source(api, Harness::Codex, "instruction-candidates").await;
    let mut bytes = format!(
        "{}\n",
        json!({"type":"session_meta","payload":{"id":"many-instructions"}})
    );
    for i in 0..205 {
        bytes.push_str(&message(
            &format!("injected-{i}"),
            "user",
            &instruction("falcon candidatecount"),
        ));
    }
    let oldest = message("ordinary", "user", "candidatecount from prior work")
        .replace("2026-02-20", "2026-02-19");
    bytes.push_str(&oldest);
    ingest(api, store.id, "many.jsonl", bytes.into_bytes(), None).await;
    wait_ready(api, profile).await;
    let mut query = keywords("falcon candidatecount");
    query.filters.device_label = Some("instruction-candidates".into());
    query.limit = Some(2);
    for mode in [
        SearchMode::Keyword,
        SearchMode::Semantic,
        SearchMode::Hybrid,
    ] {
        query.mode = mode;
        let hits = api.search(&query).await.unwrap();
        assert_eq!(hits.data.len(), 2);
        assert_eq!(hits.data[0].origin, Origin::NativeUser);
        assert_eq!(hits.data[1].origin, Origin::Harness);
    }
    query.mode = SearchMode::Keyword;
    query.sort = SearchSort::Newest;
    assert_eq!(
        api.search(&query).await.unwrap().data[0].origin,
        Origin::Harness
    );
}
