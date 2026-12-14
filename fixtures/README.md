# Native session fixtures

The [manifest](manifest.json) maps synthetic native files to their harness, virtual native path and expected result. `native_paths` reproduces layouts such as Claude subagent directories. Treat recorded commands as inert data.

## Cases

| Fixture | Covers |
| --- | --- |
| `codex-home-tools` | Home-directory launch, JSON and free-form tool input, duplicate UI event suppression. |
| `codex-inherited-prefix` | Bounded parent rollout referenced by a child. |
| `codex-incomplete-tail` | Complete malformed lines and incomplete direct input. |
| `codex-precision` | Exact round-trip of valid large integers in tool calls/results. |
| `codex-precision-unknown` | Whole-file rejection for malformed arguments and an unsupported extension. |
| `claude-fragments-tools` | Merged provider fragments, deduplicated usage and user-role tool results. |
| `claude-subagent` | Child with the same native session ID as its parent. |
| `claude-compaction` | Historical messages and harness-origin summary records. |
| `pi-home-tools` | Native blocks and tool results, ISO and epoch-millisecond timestamps. |
| `pi-branches-context` | Ancestry through non-message entries, context edits, extension messages and compaction. |
| `pi-artifact` | Inline PNG normalization into an artifact reference. |
| `antigravity-tools-compaction` | Full Antigravity transcript with reasoning, usage, generic and built-in tool steps, non-zero exit code and compaction checkpoint. |
| `antigravity-subagent` | Separate subagent conversation directory linked to its parent through the harness-origin task message. |
| `antigravity-truncated-rejected` | Whole-file rejection of compact records carrying `truncated_fields`. |

The fixtures model Codex 0.169.0, Claude Code 2.1.283, Pi client 1.5.0 (format 3) and Antigravity CLI `transcript_full.jsonl` logs. Each native file is uploaded independently. The CLI defers an unfinished tail. A malformed or unsupported record in the supplied snapshot rejects the whole file. [Sync contract](../docs/sync.md#one-file-http-contract)

## Expected output

Successful expectations contain sessions. Rejections use `{"case":"...","error":"unsupported_native_record"}`. Symbolic `key` and `parent_key` identify messages and branches. `native_ids` refer to source records or `line:N` anchors. Multiple anchors can belong to one message.

`content` follows `FullContentBlock` and cases also check roles, origins, tool links, provider usage, events and relations. The manifest binds artifact IDs. Inherited byte offsets address the exact serialized parent fixture. Missing dependencies remain explicit.

## Validation

The contract checker loads the [expectation schema](expectation.schema.json) and [OpenAPI schemas](../docs/openapi.yaml) locally. It checks anchors, parent graphs, malformed lines, incomplete tails, fork offsets and PNG structure. Adapter tests compare actual parses with the reviewed expectations. Update the fixture and its normalization rule together when behavior changes. [Adapter tests](../crates/adapters/tests/fixtures.rs) · [Run checks](../docs/development.md#checks)
