use super::support::{Server, Services, cli};
use super::{client, ingest, source, status};
use axum::{Json, Router, extract::State, routing::post};
use serde_json::{Value, json};
use sessiondb_types::*;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct MockLlm {
    calls: Mutex<Vec<String>>,
}

async fn chat_completions(
    State(mock): State<Arc<MockLlm>>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let sys = body["messages"][0]["content"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let user = body["messages"][1]["content"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    mock.calls.lock().unwrap().push(sys.clone());

    let content = if sys.contains("distilling a single AI work session") {
        let msg_id = user
            .split("[USER msg:")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .unwrap_or("");
        if user.contains("review queue") {
            json!({
                "skip": false,
                "title": "Synthetic Queue Check",
                "venture": "QueueOps",
                "specific_topic": "Review Queues",
                "summary": "Checked pending submissions in the review queue using the custom browser bridge.",
                "work_patterns": ["queue review"],
                "cross_cutting_surfaces": [{
                    "surface": "Custom Browser Bridge",
                    "note": "Used local bridge socket to inspect authenticated dashboard tabs.",
                    "message_id": msg_id
                }],
                "durable_items": [{
                    "kind": "procedure",
                    "text": "Always inspect pending queue items read-only before approving.",
                    "message_id": msg_id
                }],
                "key_message_ids": [msg_id]
            })
            .to_string()
        } else {
            json!({
                "skip": false,
                "title": "Synthetic Campaign Report",
                "venture": "Reporting",
                "specific_topic": "Campaign Reporting",
                "summary": "Refreshed campaign conversion report and verified live dashboard via browser bridge.",
                "work_patterns": ["campaign reporting"],
                "cross_cutting_surfaces": [{
                    "surface": "Custom Browser Bridge",
                    "note": "Verified upload in browser bridge without polluting analytics.",
                    "message_id": msg_id
                }],
                "durable_items": [{
                    "kind": "quirk",
                    "text": "Exclude partial UTC days when comparing weekly campaign windows.",
                    "message_id": msg_id
                }],
                "key_message_ids": [msg_id]
            })
            .to_string()
        }
    } else if sys.contains("bootstrapping an initial wiki-style graph") {
        let first_sid = user
            .lines()
            .find_map(|l| l.strip_prefix("- id="))
            .and_then(|rest| rest.split(" |").next())
            .unwrap_or("");
        json!({
            "topics": [{
                "slug": "review-queues",
                "title": "Review Queues",
                "kind": "domain",
                "scope": "Moderation queues and approval procedures.",
                "session_ids": [first_sid]
            }],
            "canonical_ownership_rules": [],
            "unassigned_session_ids": []
        })
        .to_string()
    } else if sys.contains("fast-loop router") {
        json!({
            "matched_slugs": ["review-queues"],
            "reason": "Related operational check."
        })
        .to_string()
    } else if sys.contains("SURGICAL incremental edit") {
        let msg_id = user
            .split("/messages/")
            .nth(1)
            .and_then(|s| s.get(..36))
            .unwrap_or("");
        json!({
            "change_note": "Added incremental session update",
            "edits": [{
                "old_text": "## Source Sessions",
                "new_text": format!("## Recent Updates\n\n- Added incremental note ([msg](/messages/{msg_id})).\n\n## Source Sessions")
            }]
        })
        .to_string()
    } else if sys.contains("WEEKLY SLOW LOOP") {
        let sids: Vec<String> = user
            .lines()
            .filter_map(|l| l.strip_prefix("- id="))
            .filter_map(|r| r.split(" |").next())
            .map(str::to_owned)
            .collect();
        json!({
            "reasoning": "Spawned cross-cutting browser bridge topic across both sessions.",
            "new_topics": [{
                "slug": "browser-bridge",
                "title": "Custom Browser Bridge",
                "kind": "cross_cutting",
                "scope": "Reusable browser bridge usage across unrelated workflows.",
                "session_ids": sids
            }],
            "updated_existing_topics": [{
                "slug": "review-queues",
                "title": "Review Queues",
                "kind": "domain",
                "scope": "Moderation queues and approval procedures.",
                "needs_resynthesis": true,
                "session_ids": sids
            }],
            "canonical_ownership_rules": [
                "[[browser-bridge]] owns local browser bridge procedures; [[review-queues]] links to it."
            ]
        })
        .to_string()
    } else {
        let title = user
            .lines()
            .find_map(|l| l.strip_prefix("- Title: "))
            .unwrap_or("Topic");
        let slug = user
            .lines()
            .find_map(|l| l.strip_prefix("- Slug: "))
            .unwrap_or("topic");
        let msg_id = user
            .split("/messages/")
            .nth(1)
            .and_then(|s| s.get(..36))
            .unwrap_or("");
        let peer = if slug == "review-queues" {
            "[[browser-bridge]]"
        } else {
            "[[review-queues]]"
        };
        format!(
            "# {title}\n\n**Scope:** Synthetic test scope | **Sessions:** 1\n\n## Overview\n\nSynthesized overview linking to {peer} ([msg](/messages/{msg_id})).\n\n## Source Sessions\n\n- Synthetic session ([msg](/messages/{msg_id}))\n"
        )
    };

    Json(json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": content
            }
        }]
    }))
}

fn synthetic_session(id: &str, question: &str, reply: &str) -> Vec<u8> {
    let ts = "2026-12-20T12:00:00Z";
    format!(
        "{}\n{}\n{}\n",
        json!({"type": "session_meta", "payload": {"id": id}}),
        json!({"type": "response_item", "timestamp": ts, "payload": {"type": "message", "id": "u1", "role": "user", "content": [{"type": "input_text", "text": question}]}}),
        json!({"type": "response_item", "timestamp": ts, "payload": {"type": "message", "id": "a1", "role": "assistant", "content": [{"type": "output_text", "text": reply}]}}),
    )
    .into_bytes()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires Docker and built workspace binaries"]
async fn reflection_bootstrap_fast_patch_and_weekly_cross_cutting_graph() {
    let mock = Arc::new(MockLlm::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
    let app = Router::new()
        .route("/v1/chat/completions", post(chat_completions))
        .with_state(mock.clone());
    let mock_task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let services = Services::start().await;
    let root = tempfile::tempdir().unwrap();
    let mut server = Server::start(root.path(), &services).await;
    let api = client(&server);
    let src = source(&api, Harness::Codex, "reflection-fixture").await;

    let first = ingest(
        &api,
        src.id,
        "queue.jsonl",
        synthetic_session(
            "s-queue",
            "Check the pending review queue via the browser bridge",
            "Inspected the review queue read-only via browser bridge; 0 items pending.",
        ),
        None,
    )
    .await;

    // Triggering before configuring [reflection] in server.toml returns 409.
    assert!(!api.reflection_status().await.unwrap().enabled);
    status(
        api.trigger_reflection_run(&ReflectionRunRequest {
            mode: ReflectionMode::Bootstrap,
            lookback_days: Some(30),
            until_days: None,
            idle_minutes: Some(0),
            wait: true,
        })
        .await
        .unwrap_err(),
        409,
    );

    // Configure [reflection] directly in server.toml and restart the server.
    let mut cfg_toml = std::fs::read_to_string(&server.config).unwrap();
    cfg_toml.push_str(&format!(
        "\n[reflection]\nenabled = true\nbase_url = \"{endpoint}\"\nmodel = \"synthetic-model\"\nreasoning_effort = \"none\"\ntimeout_seconds = 30\nidle_minutes = 0\nlookback_days = 30\n"
    ));
    std::fs::write(&server.config, cfg_toml).unwrap();
    server.restart(&services, "postgres").await;

    let status_after = api.reflection_status().await.unwrap();
    assert!(status_after.enabled);
    assert_eq!(status_after.model.as_deref(), Some("synthetic-model"));

    // 1. Bootstrap creates initial topical doc + session summary.
    let boot = api
        .trigger_reflection_run(&ReflectionRunRequest {
            mode: ReflectionMode::Bootstrap,
            lookback_days: Some(30),
            until_days: None,
            idle_minutes: Some(0),
            wait: true,
        })
        .await
        .unwrap();
    assert_eq!(boot.status, ReflectionRunStatus::Completed);
    assert_eq!(boot.documents_created, 1);

    let summary = api.session_summary(first.session_ids[0]).await.unwrap();
    assert_eq!(summary.title, "Synthetic Queue Check");
    assert_eq!(summary.cross_cutting_surfaces.len(), 1);

    // 2. Fast loop surgically patches review-queues when a second session arrives.
    ingest(
        &api,
        src.id,
        "report.jsonl",
        synthetic_session(
            "s-report",
            "Refresh the campaign report and verify upload in browser bridge",
            "Refreshed campaign conversion report excluding partial UTC day.",
        ),
        None,
    )
    .await;
    let fast = api
        .trigger_reflection_run(&ReflectionRunRequest {
            mode: ReflectionMode::Fast,
            lookback_days: Some(30),
            until_days: None,
            idle_minutes: Some(0),
            wait: true,
        })
        .await
        .unwrap();
    assert_eq!(fast.status, ReflectionRunStatus::Completed);
    assert_eq!(fast.documents_updated, 1);
    let patched = api.doc("review-queues").await.unwrap();
    assert_eq!(patched.version, 2);
    assert!(patched.body_md.contains("## Recent Updates"));

    // 3. Weekly slow loop spawns cross-cutting browser-bridge doc and links both directions.
    let slow = api
        .trigger_reflection_run(&ReflectionRunRequest {
            mode: ReflectionMode::Slow,
            lookback_days: Some(30),
            until_days: None,
            idle_minutes: Some(0),
            wait: true,
        })
        .await
        .unwrap();
    assert_eq!(slow.status, ReflectionRunStatus::Completed);
    assert_eq!(slow.documents_created, 1);

    let bridge = api.doc("browser-bridge").await.unwrap();
    assert_eq!(bridge.kind, DocumentKind::CrossCutting);
    assert_eq!(bridge.links_to[0].slug, "review-queues");
    assert_eq!(bridge.referenced_by[0].slug, "review-queues");

    let revisions = api
        .doc_revisions("review-queues", &ListOptions::default())
        .await
        .unwrap();
    assert_eq!(revisions.data.len(), 3);

    // 4. Verify CLI docs commands work end-to-end.
    let out = cli(&server, root.path(), &["docs", "list", "--json"]).await;
    assert!(out.status.success());
    let listed: Page<DocumentSummary> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(listed.data.len(), 2);

    server.stop();
    mock_task.abort();
}
