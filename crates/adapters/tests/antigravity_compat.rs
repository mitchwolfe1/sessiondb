use serde_json::json;
use sessiondb_adapters::{AdapterError, antigravity_conversation_id, launch_directory, parse};
use sessiondb_types::{FullContentBlock, Harness, Origin, Role, ToolInput, ToolStatus};
use std::{io::Cursor, path::PathBuf};

#[test]
fn canonical_brain_paths_and_title_unwrapping_work() {
    let path = "a0000000-0000-4000-8000-000000000010/.system_generated/logs/transcript_full.jsonl";
    assert_eq!(
        antigravity_conversation_id(path),
        Some("a0000000-0000-4000-8000-000000000010")
    );
    for skipped in [
        "a0000000-0000-4000-8000-000000000010/.system_generated/logs/transcript.jsonl",
        "a0000000-0000-4000-8000-000000000010/.system_generated/logs/chunks/transcript_full/00000000.jsonl",
        "a0000000-0000-4000-8000-000000000010/scratch/notes.jsonl",
        ".hidden/.system_generated/logs/transcript_full.jsonl",
    ] {
        assert_eq!(antigravity_conversation_id(skipped), None, "{skipped}");
    }

    let line = json!({
        "step_index": 0,
        "source": "USER_EXPLICIT",
        "type": "USER_INPUT",
        "status": "DONE",
        "created_at": "2026-11-16T12:00:00Z",
        "content": "<USER_REQUEST>\nFix the webhook retry\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nlocal time\n</ADDITIONAL_METADATA>"
    });
    let bytes = format!("{line}\n");
    let parsed = parse(Harness::Antigravity, path, bytes.as_bytes()).unwrap();
    let session = &parsed.sessions[0];
    assert_eq!(
        session.native_session_id,
        "a0000000-0000-4000-8000-000000000010"
    );
    assert_eq!(session.title(), "Fix the webhook retry");
    assert_eq!(session.messages[0].role, Role::User);
    assert_eq!(session.messages[0].origin, Origin::NativeUser);
}

#[test]
fn compact_transcript_and_chunk_paths_are_rejected() {
    let valid = format!(
        "{}\n",
        json!({"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","content":"Hello"})
    );
    for bad_path in [
        "conv-1/.system_generated/logs/transcript.jsonl",
        "conv-1/.system_generated/logs/chunks/transcript_full/00000000.jsonl",
        "transcript.jsonl",
    ] {
        assert!(
            matches!(
                parse(Harness::Antigravity, bad_path, valid.as_bytes()),
                Err(AdapterError::Unsupported)
            ),
            "{bad_path}"
        );
    }
}

#[test]
fn planner_tool_calls_and_errors_normalize_strictly() {
    let lines = [
        json!({"step_index":0,"source":"SYSTEM","type":"USER_INPUT","status":"DONE","content":"Injected prompt."}),
        json!({
            "step_index": 1,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "model": "gemini-4-neon",
            "input_tokens": 100,
            "output_tokens": 25,
            "tool_calls": [
                {"id": "call-1", "name": "run_command", "args": {"CommandLine": "cargo test"}},
                {"name": "eval_text", "args": "2 + 2"}
            ]
        }),
        json!({
            "step_index": 2,
            "source": "MODEL",
            "type": "GENERIC",
            "status": "ERROR",
            "call_id": "call-1",
            "exit_code": 2,
            "content": "command failed",
            "error": "exit status 2"
        }),
    ];
    let bytes = lines.iter().map(|v| format!("{v}\n")).collect::<String>();
    let parsed = parse(
        Harness::Antigravity,
        "conv-2/.system_generated/logs/transcript_full.jsonl",
        bytes.as_bytes(),
    )
    .unwrap();
    let session = &parsed.sessions[0];
    assert_eq!(session.messages[0].origin, Origin::Harness);
    assert_eq!(session.messages[1].model.as_deref(), Some("gemini-4-neon"));
    assert_eq!(
        session.messages[1].content,
        vec![
            FullContentBlock::ToolCall {
                call_id: Some("call-1".into()),
                name: "run_command".into(),
                input: ToolInput::Json(json!({"CommandLine": "cargo test"})),
            },
            FullContentBlock::ToolCall {
                call_id: None,
                name: "eval_text".into(),
                input: ToolInput::Text("2 + 2".into()),
            },
        ]
    );
    assert!(matches!(
        &session.messages[2].content[0],
        FullContentBlock::ToolResult {
            call_id: Some(id),
            status: ToolStatus::Error,
            content,
        } if id == "call-1" && content.len() == 2
    ));
}

#[test]
fn launch_directory_extracts_optional_workspace_metadata() {
    let with_uris = format!(
        "{}\n",
        json!({"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","workspace_uris":["file:///home/ada/my%20repo"]})
    );
    assert_eq!(
        launch_directory(Harness::Antigravity, Cursor::new(with_uris)).unwrap(),
        Some(PathBuf::from("/home/ada/my repo"))
    );
    let without_cwd = format!(
        "{}\n",
        json!({"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","content":"Hi"})
    );
    assert_eq!(
        launch_directory(Harness::Antigravity, Cursor::new(without_cwd)).unwrap(),
        None
    );
}

#[test]
fn parent_receiving_subagent_reply_does_not_become_a_subagent() {
    let lines = [
        json!({"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","content":"Start research."}),
        json!({"step_index":1,"source":"SYSTEM","type":"SYSTEM_MESSAGE","status":"DONE","content":"<SYSTEM_MESSAGE>\n[Message] timestamp=2026-11-16T12:10:05Z sender=child-conv-id priority=MESSAGE_PRIORITY_HIGH content=Done.\n</SYSTEM_MESSAGE>"}),
    ];
    let bytes = lines.iter().map(|v| format!("{v}\n")).collect::<String>();
    let parsed = parse(
        Harness::Antigravity,
        "parent-conv-id/.system_generated/logs/transcript_full.jsonl",
        bytes.as_bytes(),
    )
    .unwrap();
    assert!(parsed.sessions[0].relations.is_empty());
}
