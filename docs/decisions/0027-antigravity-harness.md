# Antigravity harness support

Status: accepted. Extends [ADR 0014](0014-sessions-and-synchronous-files.md), [ADR 0015](0015-strict-native-records-and-simple-reads.md), [ADR 0025](0025-local-sync-exclusions.md) and [ADR 0026](0026-search-prior-work.md).

SessionDB adds native collection, normalization, active-thread search context and agent skill/rule installation for Google Antigravity (`antigravity`, covering both `agy` CLI and Antigravity App/IDE).

## Transcript collection and normalization

- Default store discovery inspects `$ANTIGRAVITY_APP_DATA_DIR/brain` (when set), `~/.gemini/antigravity-cli/brain` and `~/.gemini/antigravity/brain`, deduplicated by canonical path.
- Sync collects only `<conversation_id>/.system_generated/logs/transcript_full.jsonl` files. Compact `transcript.jsonl` logs, `chunks/` duplicates and `scratch/` files are skipped locally and rejected by the adapter. Any record carrying `truncated_fields` rejects the whole file under ADR 0015.
- Conversation IDs derive from the brain directory name. `USER_INPUT`, `PLANNER_RESPONSE`, `SYSTEM_MESSAGE` and known tool execution steps normalize to canonical messages with preserved timestamps (`created_at`), thinking blocks, tool calls, token usage and tool exit-code/error status. `CHECKPOINT`, `CONVERSATION_HISTORY` and other lifecycle records remain session events.
- An opening `SYSTEM_MESSAGE` with a `[Message] ... sender=<parent_id>` header identifies a subagent session and records a `subagent` relation; later `SYSTEM_MESSAGE` deliveries on a parent session do not mark the parent as a subagent.
- Default titles and `--open-first` follow-up matching unwrap `<USER_REQUEST>...</USER_REQUEST>` envelopes without altering stored message content.

## Local privacy and search context

- Because `transcript_full.jsonl` does not embed workspace paths, the CLI resolves launch directories for `sessiondb sync exclude` from sibling store metadata (`conversation_summaries.db`, `history.jsonl` and `.system_generated/subagents/*.json`). Any excluded workspace rejects upload fail-closed; unresolved conversations remain deferred until workspace metadata appears.
- `sessiondb private` currently rejects `agy` and `antigravity` explicitly because `agy` does not expose an isolated transcript-store override without redirecting `HOME`. Use `sessiondb sync exclude <dir>` for directory-scoped privacy.
- Active-thread exclusion reads `ANTIGRAVITY_CONVERSATION_ID` when unambiguous.
- `scripts/install-harnesses` detects Antigravity (`agy` on `PATH`, `$ANTIGRAVITY_APP_DATA_DIR`, `~/.gemini/antigravity-cli` or `~/.gemini/antigravity`), installs the shared `~/.agents/skills/sessiondb/SKILL.md` skill (or updates existing native copies) and writes the managed guidance block into Antigravity's global rules (`~/.gemini/config/AGENTS.md` by default, or an existing global `AGENTS.md`/`GEMINI.md`).

## Catalog upgrade

Forward migration `0008_antigravity_harness.sql` extends the `sessions` and `sources` harness check constraints to include `'antigravity'` without modifying `0001_catalog.sql`.
