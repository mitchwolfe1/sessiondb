# Harness adapters

`sessiondb-adapters` reads supported native records without a running harness, database or model credentials. The CLI discovers source roots. The server normalizes complete files before acceptance, preserving original bytes and source-relative artifact references. An unsupported or malformed record rejects the file.

## Native support matrix

| Harness | Default transcript stores | Session structure |
| --- | --- | --- |
| Codex | `$CODEX_HOME/sessions`, `$CODEX_HOME/archived_sessions` | Rollout records, with bounded parent references on newer forks. |
| Claude Code | `$CLAUDE_CONFIG_DIR/projects` (usually `~/.claude/projects`) | Parent-linked records, including separate subagent files. |
| Pi | Configured session directory (usually `~/.pi/agent/sessions`) | Versioned header and a tree of entries. |
| Antigravity | `$ANTIGRAVITY_APP_DATA_DIR/brain`, `~/.gemini/antigravity-cli/brain`, `~/.gemini/antigravity/brain` | Step-indexed `transcript_full.jsonl` per conversation directory, with separate subagent directories. |

Explicit source roots override discovery. The parser reads supported inline artifacts and allowlisted supporting files. It treats recorded commands and remote URLs as data.

## Codex

`session_meta` supplies identity and launch metadata, `turn_context` supplies turn settings, and `response_item` supplies messages and tools. UI events can repeat an action already represented in a model item. The adapter emits that visible action once.

Function calls and results use native call IDs where available. Recorded web searches, opens and in-page finds become tool calls. A completion without an action stays an event. Tool definitions, world-state snapshots, token usage, reasoning configuration changes and agent-to-agent messages retain their native fields. Inline images become ordered artifact references.

Complete instruction and environment envelopes retain user role with harness origin. Encrypted reasoning stays opaque. Fork metadata can distinguish thread, root session and `history_base` rollout. Missing parents remain unresolved. Compaction and rollback are recorded events. Collection uses rollout files and supported artifacts.

## Claude Code

Session metadata may first appear after other records. Transcript UUIDs identify entries. A provider response ID can span several contiguous fragments on a branch. The adapter retains their anchors and counts repeated usage once. User-role `tool_result` blocks become canonical tool output.

Parent-linked attachments and other structural nodes preserve ancestry. Native titles, permission changes, session-owner, cost, bridge, tool-usage, ATIS, file-history and API request/shape/blob metadata remain events. Tool-reference results preserve the tool name, order and extension fields.

A replay can reuse message and attachment UUIDs. Each occurrence gets its own canonical ID and byte/line anchor. Subagents may share the parent’s session ID. Agent identity and file scope distinguish children, including nested workflows and `fork-context-ref` records.

## Pi

The header records the format version and optional parent session. Entry IDs and `parentId` define branches. Non-message nodes can connect conversation parents. The adapter retains ordered text, reasoning, tool calls and tool results, and extracts supported native images.

`custom` is extension state. `custom_message` contributes recorded context with harness origin. Model and thinking changes, system prompt updates, compaction, branch summaries and context edits remain events. Entry timestamps use ISO strings and nested message timestamps use epoch milliseconds.

## Antigravity

Each conversation stores a full step log at `<conversation_id>/.system_generated/logs/transcript_full.jsonl`. Sync skips truncated `transcript.jsonl` logs, chunk files and scratch files. Records carrying `truncated_fields` reject the whole file.

`USER_INPUT` preserves raw content and unwraps `<USER_REQUEST>` envelopes for default titles. `PLANNER_RESPONSE` emits ordered reasoning, text and tool-call blocks along with model and token usage counters. `GENERIC` and built-in tool steps map to tool results, marking non-zero `exit_code` or `ERROR`/`CANCELED` statuses as errors. `CHECKPOINT` records become `compaction` events, and `CONVERSATION_HISTORY` and other lifecycle steps stay events. An opening `SYSTEM_MESSAGE` with a `sender=` header links a subagent conversation to its parent.

## Compatibility and fixtures

Add a versioned synthetic fixture for each new record family, including expected normalized content, relationships and source anchors. Cover invalid input and partial tails alongside accepted records. [Native fixtures](../fixtures/README.md) · [Content contract](normalized-content.md)
