//! Parse native session snapshots without reading other paths or executing content.
//! Malformed or unsupported records reject the complete snapshot; no partial projection is returned.
mod antigravity;
mod codex;
mod tree;

pub use antigravity::transcript_conversation_id as antigravity_conversation_id;

use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sessiondb_types::{ArtifactKind, FullContentBlock, Harness, HistoryBoundary, Origin, Role};
use std::{
    collections::{HashMap, HashSet},
    io::{self, BufRead},
    path::PathBuf,
};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum AdapterError {
    #[error("native session header is missing or unsupported")]
    Unsupported,
    #[error("unsupported native record at line {line}: {reason}")]
    InvalidRecord { line: u64, reason: &'static str },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Anchor {
    pub record_id: String,
    pub line: u64,
    pub byte_offset: u64,
    pub byte_length: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeMessage {
    pub key: String,
    pub native_ids: Vec<String>,
    pub parent_key: Option<String>,
    pub role: Role,
    pub native_role: String,
    pub origin: Origin,
    pub timestamp: Option<DateTime<Utc>>,
    pub content: Vec<FullContentBlock>,
    pub provider_response_id: Option<String>,
    pub model: Option<String>,
    pub provider_usage: Option<Value>,
    pub anchors: Vec<Anchor>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeEvent {
    pub event_type: String,
    pub timestamp: Option<DateTime<Utc>>,
    pub data: Value,
    pub anchor: Anchor,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeRelation {
    pub relation_type: String,
    pub native_reference: String,
    pub history_boundary: Option<HistoryBoundary>,
}
#[derive(Debug, Clone)]
pub struct NativeArtifact {
    pub id: Uuid,
    pub media_type: String,
    pub kind: ArtifactKind,
    pub bytes: Vec<u8>,
    pub native_entry_id: String,
    pub content_index: usize,
}
#[derive(Debug, Clone)]
pub struct NativeSession {
    pub native_key: String,
    pub native_session_id: String,
    pub native_agent_id: Option<String>,
    pub recorded_cwd: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub messages: Vec<NativeMessage>,
    pub events: Vec<NativeEvent>,
    pub relations: Vec<NativeRelation>,
    pub artifacts: Vec<NativeArtifact>,
}
impl NativeSession {
    fn add_inline_image(
        &mut self,
        harness: Harness,
        record: &Record,
        index: usize,
        media_type: &str,
        data: &str,
        native_image_ids: Option<&mut HashSet<Uuid>>,
    ) -> Result<Uuid, AdapterError> {
        if !media_type.starts_with("image/") || media_type.len() == 6 {
            return Err(invalid(record, "invalid image media type"));
        }
        let bytes = STANDARD
            .decode(data)
            .map_err(|_| invalid(record, "invalid inline artifact base64"))?;
        let entry = if harness == Harness::Codex {
            format!("line:{}", record.anchor.line)
        } else {
            record.anchor.record_id.clone()
        };
        let mut id = Uuid::new_v5(
            &Uuid::NAMESPACE_URL,
            format!("sessiondb:{harness}:{}:{entry}:{index}", self.native_key).as_bytes(),
        );
        if native_image_ids.is_some_and(|ids| !ids.insert(id)) {
            // Keep the original artifact ID and give a later occurrence its own reference.
            id = Uuid::new_v5(&id, &(self.artifacts.len() as u64).to_be_bytes());
        }
        self.artifacts.push(NativeArtifact {
            id,
            media_type: media_type.into(),
            kind: ArtifactKind::Image,
            bytes,
            native_entry_id: record.anchor.record_id.clone(),
            content_index: index,
        });
        Ok(id)
    }

    pub fn title(&self) -> String {
        for (kind, field) in [("custom-title", "customTitle"), ("ai-title", "aiTitle")] {
            if let Some(title) = self
                .events
                .iter()
                .rev()
                .filter(|event| event.event_type == kind)
                .filter_map(|event| str_at(&event.data, field))
                .find_map(title_text)
            {
                return title;
            }
        }
        self.messages
            .iter()
            .filter(|m| m.origin == Origin::NativeUser)
            .flat_map(|m| &m.content)
            .find_map(|b| match b {
                FullContentBlock::Text { text } => {
                    title_text(antigravity::unwrap_user_request(text).unwrap_or(text))
                }
                _ => None,
            })
            .unwrap_or_else(|| "Untitled session".into())
    }
}

fn title_text(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut title: String = line
            .chars()
            .map(|ch| if ch.is_control() { ' ' } else { ch })
            .skip_while(|ch| ch.is_whitespace())
            .take(160)
            .collect();
        title.truncate(title.trim_end().len());
        (!title.is_empty()).then_some(title)
    })
}
#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub sessions: Vec<NativeSession>,
}

/// Only complete newline-terminated records are captured from an active JSONL file.
pub fn complete_prefix(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    &bytes[..end]
}

/// Read the launch directory from a complete native metadata record.
/// Ignore working directories in tool arguments and later turns. An absent
/// or incomplete header can acquire a directory on a subsequent append.
pub fn launch_directory(harness: Harness, mut reader: impl BufRead) -> io::Result<Option<PathBuf>> {
    #[derive(Deserialize)]
    struct Directory {
        cwd: Option<PathBuf>,
    }
    #[derive(Deserialize)]
    struct Header {
        #[serde(rename = "type")]
        kind: String,
        cwd: Option<PathBuf>,
        payload: Option<Directory>,
    }
    let mut line = Vec::new();
    loop {
        line.clear();
        reader.read_until(b'\n', &mut line)?;
        if !line.ends_with(b"\n") {
            return Ok(None);
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if harness == Harness::Claude {
            match serde_json::from_slice::<Directory>(&line) {
                Ok(Directory { cwd: None }) => continue,
                Ok(record) => return Ok(record.cwd),
                Err(_) => return Ok(None),
            }
        }
        if harness == Harness::Antigravity {
            match serde_json::from_slice::<Value>(&line) {
                Ok(record) => {
                    if let Some(dir) = antigravity::workspace_from_record(&record) {
                        return Ok(Some(PathBuf::from(dir)));
                    }
                    continue;
                }
                Err(_) => return Ok(None),
            }
        }
        return Ok(serde_json::from_slice::<Header>(&line)
            .ok()
            .and_then(|record| match (harness, record.kind.as_str()) {
                (Harness::Codex, "session_meta") => record.payload?.cwd,
                (Harness::Pi, "session") => record.cwd,
                _ => None,
            }));
    }
}

/// The adapter boundary is independent of the catalog and object store.
pub trait HarnessAdapter: Send + Sync {
    fn harness(&self) -> Harness;
    fn parse(&self, path: &str, bytes: &[u8]) -> Result<ParsedFile, AdapterError>;
}

pub struct CodexAdapter;
pub struct ClaudeAdapter;
pub struct PiAdapter;
pub struct AntigravityAdapter;
macro_rules! builtin_adapter {
    ($adapter:ident,$harness:ident) => {
        impl HarnessAdapter for $adapter {
            fn harness(&self) -> Harness {
                Harness::$harness
            }
            fn parse(&self, path: &str, bytes: &[u8]) -> Result<ParsedFile, AdapterError> {
                parse_native(self.harness(), path, bytes)
            }
        }
    };
}
builtin_adapter!(CodexAdapter, Codex);
builtin_adapter!(ClaudeAdapter, Claude);
builtin_adapter!(PiAdapter, Pi);
builtin_adapter!(AntigravityAdapter, Antigravity);

pub fn adapter(harness: Harness) -> &'static dyn HarnessAdapter {
    match harness {
        Harness::Codex => &CodexAdapter,
        Harness::Claude => &ClaudeAdapter,
        Harness::Pi => &PiAdapter,
        Harness::Antigravity => &AntigravityAdapter,
    }
}

pub fn parse(harness: Harness, path: &str, bytes: &[u8]) -> Result<ParsedFile, AdapterError> {
    adapter(harness).parse(path, bytes)
}
fn parse_native(harness: Harness, path: &str, bytes: &[u8]) -> Result<ParsedFile, AdapterError> {
    let records = records(bytes)?;
    let mut session = match harness {
        Harness::Codex => codex::parse(&records)?,
        Harness::Claude => tree::claude(path, &records)?,
        Harness::Pi => tree::pi(&records)?,
        Harness::Antigravity => antigravity::parse(path, &records)?,
    };
    resolve_calls(&mut session);
    Ok(ParsedFile {
        sessions: vec![session],
    })
}

struct Record {
    value: Value,
    anchor: Anchor,
}
fn records(bytes: &[u8]) -> Result<Vec<Record>, AdapterError> {
    let mut records = Vec::new();
    let mut offset = 0;
    for (index, line) in bytes.split_inclusive(|b| *b == b'\n').enumerate() {
        let line_number = index as u64 + 1;
        if line.iter().all(u8::is_ascii_whitespace) {
            offset += line.len();
            continue;
        }
        let value: Value =
            serde_json::from_slice(line).map_err(|_| AdapterError::InvalidRecord {
                line: line_number,
                reason: "invalid JSON",
            })?;
        if !value.is_object() {
            return Err(AdapterError::InvalidRecord {
                line: line_number,
                reason: "expected an object",
            });
        }
        let record_id = str_at(&value, "uuid")
            .or_else(|| str_at(&value, "id"))
            .or_else(|| value.get("payload").and_then(|p| str_at(p, "id")))
            .map(str::to_owned)
            .unwrap_or_else(|| format!("line:{line_number}"));
        let record = Record {
            value,
            anchor: Anchor {
                record_id,
                line: line_number,
                byte_offset: offset as u64,
                byte_length: line.len() as u64,
            },
        };
        required_str(&record.value, "type", &record)?;
        for key in ["uuid", "id"] {
            if optional_str(&record.value, key, &record)?.is_some_and(str::is_empty) {
                return Err(invalid(&record, "empty native record identifier"));
            }
        }
        validate_timestamp(&record.value, &record)?;
        records.push(record);
        offset += line.len();
    }
    Ok(records)
}
fn invalid(record: &Record, reason: &'static str) -> AdapterError {
    AdapterError::InvalidRecord {
        line: record.anchor.line,
        reason,
    }
}
fn required<'a>(value: &'a Value, key: &str, record: &Record) -> Result<&'a Value, AdapterError> {
    value
        .get(key)
        .ok_or_else(|| invalid(record, "missing required field"))
}
fn required_str<'a>(value: &'a Value, key: &str, record: &Record) -> Result<&'a str, AdapterError> {
    required(value, key, record)?
        .as_str()
        .ok_or_else(|| invalid(record, "expected a string field"))
}
fn optional_str<'a>(
    value: &'a Value,
    key: &str,
    record: &Record,
) -> Result<Option<&'a str>, AdapterError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        _ => Err(invalid(record, "expected an optional string field")),
    }
}
fn object<'a>(value: &'a Value, record: &Record) -> Result<&'a Value, AdapterError> {
    if value.is_object() {
        Ok(value)
    } else {
        Err(invalid(record, "expected an object field"))
    }
}
fn string_array(value: &Value, record: &Record) -> Result<(), AdapterError> {
    let values = value
        .as_array()
        .ok_or_else(|| invalid(record, "expected a string array"))?;
    if values.iter().any(|value| !value.is_string()) {
        return Err(invalid(record, "expected a string array"));
    }
    Ok(())
}
fn unsigned_integer(value: &Value, record: &Record) -> Result<(), AdapterError> {
    if !value
        .as_number()
        .is_some_and(|number| number.as_str().bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(invalid(record, "expected an unsigned integer"));
    }
    Ok(())
}
fn validate_timestamp(value: &Value, record: &Record) -> Result<(), AdapterError> {
    if let Some(value) = value.get("timestamp")
        && !value.is_null()
        && timestamp(value).is_none()
    {
        return Err(invalid(record, "invalid timestamp"));
    }
    Ok(())
}
fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}
fn timestamp(v: &Value) -> Option<DateTime<Utc>> {
    v.as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&Utc))
        .or_else(|| v.as_i64().and_then(DateTime::from_timestamp_millis))
}
fn native_session(id: &str, cwd: Option<&str>, time: Option<DateTime<Utc>>) -> NativeSession {
    NativeSession {
        native_key: id.into(),
        native_session_id: id.into(),
        native_agent_id: None,
        recorded_cwd: cwd.map(str::to_owned),
        started_at: time,
        messages: vec![],
        events: vec![],
        relations: vec![],
        artifacts: vec![],
    }
}
fn message(
    record: &Record,
    role: Role,
    origin: Origin,
    parent_key: Option<String>,
    content: Vec<FullContentBlock>,
) -> NativeMessage {
    let id = record.anchor.record_id.clone();
    NativeMessage {
        key: id.clone(),
        native_ids: vec![id],
        parent_key,
        role,
        native_role: role.as_str().into(),
        origin,
        timestamp: record.value.get("timestamp").and_then(timestamp),
        content,
        provider_response_id: None,
        model: None,
        provider_usage: None,
        anchors: vec![record.anchor.clone()],
    }
}
fn event(record: &Record, event_type: &str) -> NativeEvent {
    NativeEvent {
        event_type: event_type.into(),
        timestamp: record.value.get("timestamp").and_then(timestamp),
        data: record.value.clone(),
        anchor: record.anchor.clone(),
    }
}
fn role(value: &str, record: &Record) -> Result<Role, AdapterError> {
    match value {
        "user" => Ok(Role::User),
        "assistant" => Ok(Role::Assistant),
        "system" | "developer" => Ok(Role::System),
        "tool" => Ok(Role::Tool),
        _ => Err(invalid(record, "unsupported message role")),
    }
}
fn origin(role: Role) -> Origin {
    match role {
        Role::Assistant => Origin::Model,
        Role::Tool => Origin::Tool,
        Role::User => Origin::NativeUser,
        Role::System => Origin::Harness,
        Role::Unknown => Origin::Unknown,
    }
}
fn resolve_calls(session: &mut NativeSession) {
    let mut counts = HashMap::<String, usize>::new();
    for block in session.messages.iter().flat_map(|m| &m.content) {
        if let FullContentBlock::ToolCall {
            call_id: Some(id), ..
        } = block
        {
            *counts.entry(id.clone()).or_default() += 1;
        }
    }
    for m in &mut session.messages {
        for b in &mut m.content {
            if let FullContentBlock::ToolResult { call_id, .. } = b
                && call_id.as_ref().is_none_or(|id| counts.get(id) != Some(&1))
            {
                *call_id = None;
            }
        }
    }
}
fn resolve_parent<'a>(
    mut id: Option<&'a str>,
    parents: &'a HashMap<String, Option<String>>,
    messages: &HashMap<String, String>,
) -> Option<String> {
    let mut seen = HashSet::new();
    while let Some(current) = id {
        if !seen.insert(current) {
            return None;
        }
        if let Some(key) = messages.get(current) {
            return Some(key.clone());
        }
        id = parents.get(current).and_then(|p| p.as_deref());
    }
    None
}
