# Living topical documents and scheduled reflection

Status: accepted. Extends [ADR 0014](0014-sessions-and-synchronous-files.md), [ADR 0017](0017-fixed-secret-environment-variables.md), [ADR 0022](0022-on-demand-history.md) and [ADR 0023](0023-native-hybrid-search.md).

SessionDB adds optional, provider-backed reflection that distills accepted sessions into per-session summaries and maintains a wiki-style graph of living topical documents inside the same shared collection.

## Context

On-demand hybrid search finds specific past exchanges well, but subsystem and venture knowledge fragments across many sessions over time. Catching up on a recurring area—what a system is, how the team typically operates it, which decisions were later reversed, and what cross-cutting tooling quirks exist—requires synthesizing across sessions rather than reading one hit at a time.

Conversely, destructive or uncited memory rewrites introduce subtle misstatements that compound across cycles. Topical documents therefore remain derived, versioned artifacts anchored to immutable SessionDB originals rather than replacements for raw history.

## Decision

### Three-layer model

1. **Raw sessions** remain immutable ground truth under ADR 0014 and ADR 0015.
2. **Session summaries** form a compact derived middle layer: one structured summary per settled session capturing both primary domain work (*what* happened, outcome, grounded takeaways) and notable cross-cutting surfaces (*how* it was done—custom plugins, network/VPN setups, shared infrastructure, MCP connectors).
3. **Topical documents** form a wiki-style linked graph of living domain briefings. Each document combines high-level synthesis (overview, recurring work patterns, recent arc and open threads) with grounded operational specifics (procedures, decisions, preferences, gotchas). Documents link to related documents using `[[slug]]` syntax, maintain automatic relational backlinks, keep append-only revision history, and cite underlying SessionDB messages with `/messages/<uuid>` links.

### Two-speed reflection loops

Unlike semantic embeddings ([ADR 0023](0023-native-hybrid-search.md)), reflection has no vector-dimension lock-in across stored rows. Operators therefore configure reflection directly in an optional `[reflection]` section of `server.toml` (base URL, model, optional `reasoning_effort`, and cadence) and supply any Bearer token via the fixed `SESSIONDB_REFLECTION_API_KEY` environment variable under [ADR 0017](0017-fixed-secret-environment-variables.md). No database profile table or CLI create/enable dance is required, and keeping `base_url` in server-side TOML avoids exposing credentialed provider URLs to API callers. Without an enabled `[reflection]` section, core sync, reads, search and manual document endpoints operate normally.

When enabled, `sessiondb-server` runs two background loops (and exposes explicit manual triggers for bootstrap, fast, and slow runs):

- **Fast loop (hourly default):** Selects settled sessions idle beyond `idle_minutes` whose latest message sequence has not yet been summarized, rolls up or skips automated child subagents, generates or refreshes each session summary, routes it against the existing topic directory (0, 1 or multiple docs; no doc creation), and applies localized surgical edits to matching topical documents.
- **Slow loop (weekly default):** Scans all recent session summaries across the lookback window—both previously routed and unrouted—alongside the current topic graph. It births new documents for emerging domains and cross-cutting tools/workflows that have accumulated reusable knowledge, splits overloaded topics, establishes canonical ownership rules so overlapping documents link instead of duplicating, and cleanly re-synthesizes active documents.

### Grounding and hygiene invariants

- Original sessions and messages are never modified or deleted by reflection.
- Every document write appends a row to `document_revisions` and recomputes outgoing `[[slug]]` links in `document_links`.
- Generated Markdown is validated before storage: stray tool-call markup is rejected and retried, message UUIDs referenced in `/messages/<uuid>` links are verified against `messages.id` in PostgreSQL, and broken `[[slug]]` links are avoided against the active topic directory.
- Stored message citations use relative `/messages/<uuid>` paths so the local web viewer navigates in-app on any port and the CLI expands them to the configured viewer URL.

## Consequences

- Forward migration `0009_reflection_documents.sql` adds `session_summaries`, `documents`, `document_revisions`, `document_sessions`, `document_links` and `reflection_runs` on stock PostgreSQL without touching `0001_catalog.sql` or requiring `pgvector`.
- Because reflection lives inside SessionDB's server, CLI, SDK, local viewer and agent skill, every teammate and harness shares the same evolving briefings with zero extra repositories or manual review bottlenecks, while revision history and per-session summaries allow safe rollback or full regeneration at any time.
- See [reflection and topical documents](../reflection.md) for profile configuration, schedules, CLI usage and viewer navigation.
