# Normalized content

Each message has a canonical role, native role, origin, sequence, conversation parent and ordered content blocks. A response can contain multiple blocks. [OpenAPI schemas](openapi.yaml)

## Messages and content blocks

| Type | Fields | Meaning |
| --- | --- | --- |
| `text` | `text` | Recorded text. |
| `reasoning` | `text`, optional `redacted` | Reasoning the harness recorded. |
| `tool_call` | `call_id`, `name`, `input` | Invocation. An unavailable native link ID is null. |
| `tool_result` | `call_id`, `status`, `content` | Output with status `success`, `error` or `unknown`. |
| `json` | `value` | Any native structured JSON value, including null. |
| `artifact` | `artifact_id`, `media_type`, `kind`, optional `alt` | Reference to media bytes served by the API. |
| `content_reference` | `content_url`, `block_index`, `original_type` | Preview-only pointer to a full block. |

Tool output can contain text, JSON or artifact blocks. A unique native call ID links the result to its invocation within the session/source scope. Ambiguous links get a null `call_id`.

## Tool inputs

The `encoding` field distinguishes parsed JSON arguments from free-form tool text.

```json
{"encoding":"json","value":{"command":"pwd"}}
```

```json
{"encoding":"text","value":"text(2 + 2);"}
```

Malformed function-argument JSON rejects the file. Free-form input and string output keep their text representation. Native JSON uses arbitrary precision so large integers round-trip exactly.

## Provider normalization

- **Codex** emits model-facing messages and tool calls once. Lifecycle, compaction and rollback records remain events.
- **Claude Code** coalesces contiguous fragments of the same provider response on the same branch, retaining block order, native anchors and one usage snapshot. Wire user messages with mixed text and tool results split in native order.
- **Pi** preserves ordered native blocks, maps `toolResult` to the tool role and follows ancestry through intervening non-message entries.
- **Antigravity** normalizes `USER_INPUT`, `PLANNER_RESPONSE`, `SYSTEM_MESSAGE` and tool steps from `transcript_full.jsonl`, keeps `CHECKPOINT` and lifecycle steps as events, and rejects truncated `transcript.jsonl` records.

Origins are `native_user`, `model`, `tool`, `harness` or `unknown`. A native user role alone cannot establish human authorship. Generated summaries and injected context can have harness origin. Usage counters retain their provider’s shape. [Adapter details](harness-adapters.md)

## History and inheritance

The default message list includes alternate branches. Select a leaf with `leaf_id`. Context edits and compaction preserve earlier history. Inherited rollouts refer to the parent through `history_boundary`, with the rollout ID and exclusive ordinal/byte limits. A legacy native `thread_id` in this reference can denote a rollout. Native bundles include available dependencies and name missing ones.

Message `source_refs` identify the original file generation, native record, line and byte range. Multiple native anchors can contribute to one canonical message.

## Previews and expansion

Single-message and list reads allow 64 KiB of encoded content per message. A branch-context read allows 2 KiB. Both budgets include JSON escaping. The current server prioritizes visible user and assistant text and returns blocks in their recorded order. A long answer shows its opening paragraph, clipped at a UTF-8 boundary if necessary. Oversized structured blocks become references.

When `truncated` is true, follow `content_url` or run `sessiondb messages content MESSAGE_ID` for full canonical blocks. Search and reference block indexes address that full content. Expansion reads the current message and may see a concurrent update. Artifact bytes have separate content URLs. [Synthetic fixtures](../fixtures/README.md)
