use super::*;
use sessiondb_types::{ToolInput, ToolOutputBlock, ToolStatus};

const USAGE_FIELDS: &[&str] = &[
    "input_tokens",
    "cache_read_tokens",
    "output_tokens",
    "cache_write_tokens",
    "reasoning_tokens",
    "total_tokens",
];

/// Extract the conversation ID from a canonical Antigravity brain path:
/// `<conversation_id>/.system_generated/logs/transcript_full.jsonl`.
pub fn transcript_conversation_id(path: &str) -> Option<&str> {
    let mut parts = path.split('/');
    let id = parts.next()?;
    if parts.next() != Some(".system_generated")
        || parts.next() != Some("logs")
        || parts.next() != Some("transcript_full.jsonl")
        || parts.next().is_some()
    {
        return None;
    }
    valid_conversation_id(id).then_some(id)
}

fn valid_conversation_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && !id
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control() || matches!(b, b'/' | b'\\'))
}

fn session_id_from_path(path: &str) -> Result<Option<&str>, AdapterError> {
    if let Some(id) = transcript_conversation_id(path) {
        return Ok(Some(id));
    }
    if path.split('/').any(|part| part == ".system_generated") {
        return Err(AdapterError::Unsupported);
    }
    let filename = path.rsplit('/').next().unwrap_or(path);
    if filename == "transcript.jsonl" {
        return Err(AdapterError::Unsupported);
    }
    let stem = filename
        .strip_suffix(".jsonl")
        .filter(|s| valid_conversation_id(s));
    Ok(stem)
}

pub(super) fn file_uri_to_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let path = rest
        .strip_prefix("localhost/")
        .map(|_| &rest["localhost".len()..])
        .or_else(|| rest.starts_with('/').then_some(rest))?;
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(out).ok()?;
    (!decoded.contains('\0')).then_some(decoded)
}

pub(super) fn workspace_from_record(value: &Value) -> Option<String> {
    str_at(value, "cwd")
        .or_else(|| str_at(value, "workspace"))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            value
                .get("workspace_uris")
                .and_then(Value::as_array)?
                .iter()
                .filter_map(Value::as_str)
                .find_map(file_uri_to_path)
        })
}

pub(super) fn unwrap_user_request(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    let rest = trimmed.strip_prefix("<USER_REQUEST>")?;
    let (body, _) = rest.split_once("</USER_REQUEST>")?;
    let body = body.trim();
    (!body.is_empty()).then_some(body)
}

pub(super) fn parse(path: &str, records: &[Record]) -> Result<NativeSession, AdapterError> {
    if records.is_empty() {
        return Err(AdapterError::Unsupported);
    }
    let path_id = session_id_from_path(path)?;
    let record_id = records
        .iter()
        .find_map(|r| str_at(&r.value, "conversation_id"));
    let native_id = match (path_id, record_id) {
        (Some(p), Some(r)) if transcript_conversation_id(path).is_some() => {
            if p != r {
                return Err(invalid(
                    &records[0],
                    "inconsistent native session identifier",
                ));
            }
            p
        }
        (Some(p), None) => p,
        (_, Some(r)) if valid_conversation_id(r) => r,
        _ => return Err(AdapterError::Unsupported),
    };
    let cwd = records.iter().find_map(|r| workspace_from_record(&r.value));
    let started_at = records
        .iter()
        .find_map(|r| r.value.get("created_at").and_then(timestamp));
    let mut session = native_session(native_id, cwd.as_deref(), started_at);
    let mut parent: Option<String> = None;
    let mut seen_subagent_parents = HashSet::new();

    for record in records {
        let value = &record.value;
        if value.get("truncated_fields").is_some_and(|v| !v.is_null()) {
            return Err(invalid(record, "truncated Antigravity transcript record"));
        }
        if let Some(cid) = optional_str(value, "conversation_id", record)? {
            if !valid_conversation_id(cid) {
                return Err(invalid(record, "empty native session identifier"));
            }
            if cid != native_id {
                return Err(invalid(record, "inconsistent native session identifier"));
            }
        }
        unsigned_integer(required(value, "step_index", record)?, record)?;
        let source = required_str(value, "source", record)?;
        if !matches!(
            source,
            "USER_EXPLICIT" | "USER_IMPLICIT" | "USER" | "MODEL" | "SYSTEM" | "TOOL"
        ) {
            return Err(invalid(record, "unsupported step source"));
        }
        let status = required_str(value, "status", record)?;
        if !matches!(
            status,
            "DONE"
                | "ERROR"
                | "CANCELED"
                | "CANCELLED"
                | "PENDING"
                | "RUNNING"
                | "ACTIVE"
                | "WAITING_FOR_USER"
                | "SKIPPED"
                | "UNSPECIFIED"
        ) {
            return Err(invalid(record, "unsupported step status"));
        }
        validate_created_at(value, record)?;
        let created_at = value.get("created_at").and_then(timestamp);
        let content_text = optional_str(value, "content", record)?;
        let thinking = optional_str(value, "thinking", record)?;
        let error_text = optional_str(value, "error", record)?;
        let model = optional_str(value, "model", record)?;
        let call_id = optional_str(value, "call_id", record)?.map(str::to_owned);
        let exit_code = optional_i64(value, "exit_code", record)?;
        optional_str(value, "cwd", record)?;
        optional_str(value, "workspace", record)?;
        if let Some(uris) = value.get("workspace_uris").filter(|v| !v.is_null()) {
            string_array(uris, record)?;
        }
        let usage = extract_usage(value, record)?;
        let kind = required_str(value, "type", record)?;

        if kind != "PLANNER_RESPONSE" && value.get("tool_calls").is_some_and(|v| !v.is_null()) {
            return Err(invalid(record, "unexpected tool_calls on step"));
        }

        match kind {
            "USER_INPUT" => {
                if !matches!(
                    source,
                    "USER_EXPLICIT" | "USER_IMPLICIT" | "USER" | "SYSTEM"
                ) {
                    return Err(invalid(record, "unsupported user step source"));
                }
                let origin = if matches!(source, "USER_EXPLICIT" | "USER") {
                    Origin::NativeUser
                } else {
                    Origin::Harness
                };
                let blocks = content_text
                    .map(|text| vec![FullContentBlock::text(text)])
                    .unwrap_or_default();
                let mut m = message(record, Role::User, origin, parent.clone(), blocks);
                m.native_role = source.into();
                m.timestamp = created_at;
                parent = Some(m.key.clone());
                session.messages.push(m);
            }
            "PLANNER_RESPONSE" => {
                if source != "MODEL" {
                    return Err(invalid(record, "unsupported planner step source"));
                }
                let mut blocks = Vec::new();
                if let Some(text) = thinking.filter(|s| !s.is_empty()) {
                    blocks.push(FullContentBlock::Reasoning {
                        text: text.into(),
                        redacted: false,
                    });
                }
                if let Some(text) = content_text.filter(|s| !s.is_empty()) {
                    blocks.push(FullContentBlock::text(text));
                }
                if let Some(calls) = value.get("tool_calls").filter(|v| !v.is_null()) {
                    let calls = calls
                        .as_array()
                        .ok_or_else(|| invalid(record, "expected a tool_calls array"))?;
                    for call in calls {
                        let call = object(call, record)?;
                        let name = required_str(call, "name", record)?;
                        if name.is_empty() {
                            return Err(invalid(record, "empty tool call name"));
                        }
                        let id = optional_str(call, "id", record)?;
                        if id.is_some_and(str::is_empty) {
                            return Err(invalid(record, "empty native call identifier"));
                        }
                        let input = match call.get("args") {
                            None | Some(Value::Null) => ToolInput::Json(serde_json::json!({})),
                            Some(Value::String(text)) => ToolInput::Text(text.clone()),
                            Some(other) => ToolInput::Json(other.clone()),
                        };
                        blocks.push(FullContentBlock::ToolCall {
                            call_id: id.map(str::to_owned),
                            name: name.into(),
                            input,
                        });
                    }
                }
                let mut m = message(
                    record,
                    Role::Assistant,
                    Origin::Model,
                    parent.clone(),
                    blocks,
                );
                m.native_role = source.into();
                m.timestamp = created_at;
                m.model = model.map(str::to_owned);
                m.provider_usage = usage;
                parent = Some(m.key.clone());
                session.messages.push(m);
            }
            "SYSTEM_MESSAGE" => {
                if source != "SYSTEM" {
                    return Err(invalid(record, "unsupported system step source"));
                }
                // Only an opening SYSTEM_MESSAGE identifies a subagent's parent;
                // later SYSTEM_MESSAGE steps on a parent deliver replies from children.
                if session.messages.is_empty()
                    && let Some(text) = content_text
                    && let Some(sender) = subagent_sender(text)
                    && sender != native_id
                    && seen_subagent_parents.insert(sender.to_owned())
                {
                    session.relations.push(NativeRelation {
                        relation_type: "subagent".into(),
                        native_reference: sender.into(),
                        history_boundary: None,
                    });
                }
                let blocks = content_text
                    .map(|text| vec![FullContentBlock::text(text)])
                    .unwrap_or_default();
                let mut m = message(
                    record,
                    Role::System,
                    Origin::Harness,
                    parent.clone(),
                    blocks,
                );
                m.native_role = source.into();
                m.timestamp = created_at;
                parent = Some(m.key.clone());
                session.messages.push(m);
            }
            k if is_tool_step(k) => {
                if !matches!(source, "MODEL" | "TOOL") {
                    return Err(invalid(record, "unsupported tool step source"));
                }
                let tool_status = if matches!(status, "ERROR" | "CANCELED" | "CANCELLED")
                    || exit_code.is_some_and(|code| code != 0)
                {
                    ToolStatus::Error
                } else if status == "DONE" {
                    ToolStatus::Success
                } else {
                    ToolStatus::Unknown
                };
                let mut outputs = Vec::new();
                if let Some(text) = content_text {
                    outputs.push(ToolOutputBlock::Text { text: text.into() });
                }
                if let Some(err) = error_text
                    && content_text != Some(err)
                {
                    outputs.push(ToolOutputBlock::Text { text: err.into() });
                }
                let blocks = vec![FullContentBlock::ToolResult {
                    call_id,
                    status: tool_status,
                    content: outputs,
                }];
                let mut m = message(record, Role::Tool, Origin::Tool, parent.clone(), blocks);
                m.native_role = kind.into();
                m.timestamp = created_at;
                parent = Some(m.key.clone());
                session.messages.push(m);
            }
            k if event_type(k).is_some() => {
                let mut ev = event(record, event_type(k).expect("checked above"));
                ev.timestamp = created_at;
                session.events.push(ev);
            }
            _ => return Err(invalid(record, "unsupported outer record kind")),
        }
    }
    Ok(session)
}

fn is_tool_step(kind: &str) -> bool {
    matches!(
        kind,
        "GENERIC"
            | "RUN_COMMAND"
            | "COMMAND_STATUS"
            | "SEND_COMMAND_INPUT"
            | "READ_TERMINAL"
            | "VIEW_FILE"
            | "VIEW_FILE_OUTLINE"
            | "VIEW_CODE_ITEM"
            | "VIEW_CONTENT_CHUNK"
            | "WRITE_TO_FILE"
            | "REPLACE_FILE_CONTENT"
            | "MULTI_REPLACE_FILE_CONTENT"
            | "CODE_ACTION"
            | "GREP_SEARCH"
            | "FIND_BY_NAME"
            | "LIST_DIR"
            | "READ_URL_CONTENT"
            | "SEARCH_WEB"
            | "MCP_TOOL"
            | "LIST_RESOURCES"
            | "READ_RESOURCE"
            | "GENERATE_IMAGE"
            | "BROWSER_SUBAGENT"
            | "READ_BROWSER_PAGE"
            | "SUBAGENT"
            | "WORKFLOW"
            | "NOTIFY_USER"
            | "READ_FILE"
            | "EDIT_FILE"
            | "WRITE_FILE"
            | "INVOKE_SUBAGENT"
            | "RUN_WORKFLOW"
            | "SCHEDULE"
            | "ASK_QUESTION"
            | "UPDATE_STEPS"
            | "SEND_MESSAGE"
            | "MANAGE_TASK"
            | "MANAGE_SUBAGENTS"
            | "DEFINE_SUBAGENT"
            | "SWARM"
    )
}

fn event_type(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "CHECKPOINT" => "compaction",
        "CONVERSATION_HISTORY" => "conversation_history",
        "EPHEMERAL_MESSAGE" => "ephemeral_message",
        "MEMORY" => "memory",
        "KNOWLEDGE_ARTIFACTS" => "knowledge_artifacts",
        "TASK_BOUNDARY" => "task_boundary",
        "PLAN_INPUT" => "plan_input",
        "SUBAGENT_STATUS" => "subagent_status",
        "USER_SETTINGS_CHANGE" => "user_settings_change",
        "MODEL_CHANGE" => "model_change",
        "ERROR_MESSAGE" => "error_message",
        _ => return None,
    })
}

fn validate_created_at(value: &Value, record: &Record) -> Result<(), AdapterError> {
    if let Some(ts) = value.get("created_at")
        && !ts.is_null()
        && timestamp(ts).is_none()
    {
        return Err(invalid(record, "invalid timestamp"));
    }
    Ok(())
}

fn optional_i64(value: &Value, key: &str, record: &Record) -> Result<Option<i64>, AdapterError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(Some)
            .ok_or_else(|| invalid(record, "expected an integer field")),
    }
}

fn extract_usage(value: &Value, record: &Record) -> Result<Option<Value>, AdapterError> {
    let mut map = serde_json::Map::new();
    for &field in USAGE_FIELDS {
        if let Some(v) = value.get(field).filter(|v| !v.is_null()) {
            unsigned_integer(v, record)?;
            map.insert(field.into(), v.clone());
        }
    }
    Ok((!map.is_empty()).then_some(Value::Object(map)))
}

fn subagent_sender(content: &str) -> Option<&str> {
    for line in content.lines() {
        let Some(rest) = line.trim().strip_prefix("[Message]") else {
            continue;
        };
        for token in rest.split_whitespace() {
            if let Some(sender) = token.strip_prefix("sender=")
                && valid_conversation_id(sender)
            {
                return Some(sender);
            }
        }
    }
    None
}
