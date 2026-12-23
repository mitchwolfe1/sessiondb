use serde_json::Value;
use std::collections::HashSet;
use uuid::Uuid;

const MAX_TRANSCRIPT_CHARS: usize = 24_000;
const SKIP_TOOLS: &[&str] = &["update_focus", "update_steps", "todo_write"];

pub(crate) struct RawMessageRow {
    pub id: Uuid,
    pub sequence: i64,
    pub role: String,
    pub origin: String,
    pub content: Value,
}

pub(crate) struct FormattedTranscript {
    pub text: String,
    pub user_turns: usize,
    pub max_sequence: i64,
    pub valid_message_ids: HashSet<Uuid>,
}

/// Strip harness wrapper envelopes (`<USER_REQUEST>`, `<ADDITIONAL_METADATA>`, etc.) from user text.
pub(crate) fn clean_user_text(raw: &str) -> String {
    if let Some(start) = raw.find("<USER_REQUEST>") {
        let after = &raw[start + "<USER_REQUEST>".len()..];
        if let Some(end) = after.find("</USER_REQUEST>") {
            return after[..end].trim().to_owned();
        }
    }
    let mut text = raw.to_owned();
    for (open, close) in [
        ("<ADDITIONAL_METADATA>", "</ADDITIONAL_METADATA>"),
        ("<SYSTEM_MESSAGE>", "</SYSTEM_MESSAGE>"),
        ("<USER_SETTINGS_CHANGE>", "</USER_SETTINGS_CHANGE>"),
    ] {
        while let Some(s) = text.find(open) {
            if let Some(rel_e) = text[s..].find(close) {
                text.replace_range(s..s + rel_e + close.len(), "");
            } else {
                break;
            }
        }
    }
    text.trim().to_owned()
}

fn truncate_middle(text: &str, head_limit: usize, tail_limit: usize) -> String {
    if text.len() <= head_limit + tail_limit + 32 {
        return text.to_owned();
    }
    let h = text.floor_char_boundary(head_limit);
    let t_start = text.ceil_char_boundary(text.len().saturating_sub(tail_limit));
    format!("{}\n...[truncated]...\n{}", &text[..h], &text[t_start..])
}

/// Format stored normalized messages into a compact high-signal transcript preserving real UUIDs.
pub(crate) fn format_transcript(messages: &[RawMessageRow]) -> FormattedTranscript {
    let mut lines = Vec::new();
    let mut user_turns = 0usize;
    let mut max_sequence = 0i64;
    let mut valid_message_ids = HashSet::new();

    for m in messages {
        if m.sequence > max_sequence {
            max_sequence = m.sequence;
        }
        if m.origin == "harness" {
            continue;
        }
        let Some(blocks) = m.content.as_array() else {
            continue;
        };

        match m.role.as_str() {
            "user" => {
                let joined: Vec<&str> = blocks
                    .iter()
                    .filter_map(|b| {
                        (b.get("type").and_then(Value::as_str) == Some("text"))
                            .then(|| b.get("text").and_then(Value::as_str))
                            .flatten()
                    })
                    .collect();
                let cleaned = clean_user_text(&joined.join("\n"));
                if cleaned.is_empty() {
                    continue;
                }
                user_turns += 1;
                valid_message_ids.insert(m.id);
                let bounded = truncate_middle(&cleaned, 1800, 500);
                lines.push(format!("[USER msg:{}]\n{bounded}", m.id));
            }
            "assistant" => {
                let texts: Vec<&str> = blocks
                    .iter()
                    .filter_map(|b| {
                        (b.get("type").and_then(Value::as_str) == Some("text"))
                            .then(|| b.get("text").and_then(Value::as_str).map(str::trim))
                            .flatten()
                            .filter(|s| !s.is_empty())
                    })
                    .collect();
                let mut tool_calls = Vec::new();
                for b in blocks {
                    if b.get("type").and_then(Value::as_str) == Some("tool_call") {
                        let name = b.get("name").and_then(Value::as_str).unwrap_or("tool");
                        if SKIP_TOOLS.contains(&name) {
                            continue;
                        }
                        let inp = b.get("input").unwrap_or(&Value::Null);
                        let val = inp.get("value").unwrap_or(inp);
                        let hint_raw = val
                            .get("CommandLine")
                            .or_else(|| val.get("cmd"))
                            .or_else(|| val.get("Path"))
                            .or_else(|| val.get("query"))
                            .or_else(|| val.get("url"))
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                            .unwrap_or_else(|| val.to_string());
                        if hint_raw.contains("SKILL.md") {
                            continue;
                        }
                        let compact: String =
                            hint_raw.split_whitespace().collect::<Vec<_>>().join(" ");
                        let end = compact.floor_char_boundary(compact.len().min(140));
                        tool_calls.push(format!("{name}({})", &compact[..end]));
                    }
                }
                if !texts.is_empty() {
                    valid_message_ids.insert(m.id);
                    let joined = truncate_middle(&texts.join("\n"), 2000, 800);
                    let tc_note = if tool_calls.is_empty() {
                        String::new()
                    } else {
                        let shown = &tool_calls[..tool_calls.len().min(5)];
                        format!("\n  [tools: {}]", shown.join("; "))
                    };
                    lines.push(format!("[ASSISTANT msg:{}]\n{joined}{tc_note}", m.id));
                } else if !tool_calls.is_empty() {
                    let shown = &tool_calls[..tool_calls.len().min(4)];
                    lines.push(format!("[ACTION] {}", shown.join("; ")));
                }
            }
            "tool" => {
                for b in blocks {
                    if b.get("type").and_then(Value::as_str) == Some("tool_result")
                        && b.get("status").and_then(Value::as_str) == Some("error")
                    {
                        let raw_err = b.get("content").map(Value::to_string).unwrap_or_default();
                        let compact: String =
                            raw_err.split_whitespace().collect::<Vec<_>>().join(" ");
                        let end = compact.floor_char_boundary(compact.len().min(220));
                        lines.push(format!("[TOOL_ERROR] {}", &compact[..end]));
                    }
                }
            }
            _ => {}
        }
    }

    let full = lines.join("\n\n");
    let text = if full.len() > MAX_TRANSCRIPT_CHARS {
        let head = full.floor_char_boundary((MAX_TRANSCRIPT_CHARS as f64 * 0.55) as usize);
        let tail_start = full.ceil_char_boundary(
            full.len()
                .saturating_sub((MAX_TRANSCRIPT_CHARS as f64 * 0.42) as usize),
        );
        format!(
            "{}\n\n...[MIDDLE OF LONG SESSION OMITTED]...\n\n{}",
            &full[..head],
            &full[tail_start..]
        )
    } else {
        full
    };

    FormattedTranscript {
        text,
        user_turns,
        max_sequence,
        valid_message_ids,
    }
}

/// Extract a brief plain-text excerpt from one stored message's content JSON.
pub(crate) fn message_excerpt(content: &Value, max_bytes: usize) -> String {
    let Some(blocks) = content.as_array() else {
        return String::new();
    };
    let texts: Vec<&str> = blocks
        .iter()
        .filter_map(|b| {
            (b.get("type").and_then(Value::as_str) == Some("text"))
                .then(|| b.get("text").and_then(Value::as_str).map(str::trim))
                .flatten()
                .filter(|s| !s.is_empty())
        })
        .collect();
    let cleaned = clean_user_text(&texts.join(" "));
    let compact: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = compact.floor_char_boundary(compact.len().min(max_bytes));
    compact[..end].to_owned()
}

/// Detect whether a session's `relations` JSON marks it as a child subagent.
pub(crate) fn is_subagent_session(relations: &Value) -> bool {
    relations.as_array().is_some_and(|arr| {
        arr.iter()
            .any(|r| r.get("type").and_then(Value::as_str) == Some("subagent"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn formats_transcript_skipping_harness_and_unwrapping_user_request() {
        let u_id = Uuid::new_v4();
        let a_id = Uuid::new_v4();
        let h_id = Uuid::new_v4();
        let rows = vec![
            RawMessageRow {
                id: h_id,
                sequence: 0,
                role: "user".into(),
                origin: "harness".into(),
                content: json!([{"type": "text", "text": "injected prompt"}]),
            },
            RawMessageRow {
                id: u_id,
                sequence: 1,
                role: "user".into(),
                origin: "native_user".into(),
                content: json!([{"type": "text", "text": "<USER_REQUEST>\nCheck review queue\n</USER_REQUEST>\n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>"}]),
            },
            RawMessageRow {
                id: a_id,
                sequence: 2,
                role: "assistant".into(),
                origin: "model".into(),
                content: json!([
                    {"type": "reasoning", "text": "internal thought"},
                    {"type": "tool_call", "name": "run_command", "input": {"CommandLine": "flyctl ssh console"}},
                    {"type": "text", "text": "Queue is clear."}
                ]),
            },
        ];
        let formatted = format_transcript(&rows);
        assert_eq!(formatted.user_turns, 1);
        assert_eq!(formatted.max_sequence, 2);
        assert!(formatted.valid_message_ids.contains(&u_id));
        assert!(formatted.valid_message_ids.contains(&a_id));
        assert!(!formatted.valid_message_ids.contains(&h_id));
        assert!(formatted.text.contains("Check review queue"));
        assert!(formatted.text.contains("Queue is clear."));
        assert!(formatted.text.contains("flyctl ssh console"));
        assert!(!formatted.text.contains("injected prompt"));
        assert!(!formatted.text.contains("internal thought"));
    }

    #[test]
    fn detects_subagent_relation() {
        assert!(is_subagent_session(&json!([{"type": "subagent"}])));
        assert!(!is_subagent_session(
            &json!([{"type": "inherited_context"}])
        ));
    }
}
