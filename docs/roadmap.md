# Delivery plan

[Implementation status](implementation.md) lists features available in the current checkout. The remaining work centers on broad questions about past work, timelines, reviewed memories, project administration and additional exports.

## Storage and sync

The first build stores, reads and exports native sessions through one authenticated API. Codex, Claude Code, Pi and Antigravity adapters support backfill, appends, rewrites, branches and subagents. Workstations handle pending snapshots and recovery through polling and login services. Deployed catalog changes use forward migrations. [First build](first-build.md) · [Shared access](decisions/0013-instance-api-key.md) · [Upload contract](decisions/0014-sessions-and-synchronous-files.md)

## Session search

PostgreSQL ranks full exchanges across the eligible archive. The CLI, SDK and API return excerpts, source links and branch-aware message reads. The index covers existing sessions and follows accepted appends and rewrites. Member and device labels narrow personal or workstation lookups. [Keyword search](search-and-embeddings.md#keyword-search) · [Team history](decisions/0024-team-history.md)

## Optional semantic search

An enabled profile queues embeddings for accepted exchange text. Hybrid search combines exact pgvector and keyword ranks, including fresh keyword hits while embeddings catch up. The browser pilot compares task completion, source use and model work under several client installations. [Retrieval contract](search-and-embeddings.md) · [Browser pilot](../dev/evals/browser/README.md#native-sessiondb-pilot)

## Broad questions about past work

Agents can already compare independent sessions, check exceptions and cite original decisions. For archive-wide frequency questions, add a client-side scan over a declared project and time range. Report the unit, duplicates, count, denominator and coverage. Use a frozen corpus for reproducible counts.

## Timelines, briefings and reviewed memories

Add ordered timelines and task-specific briefings on demand. Each reviewed memory should retain its scope, review status and supporting message URLs. [On-demand history decision](decisions/0022-on-demand-history.md)

## V1 release

Complete the tested platform matrix, SDK publication guidance, project administration and normalized JSONL/STS exports. Ship client archives with checksums and document upgrades, limits, backup and restore. Later candidates include a browser application, more harnesses, ATIF and tracing integrations, analytics and native resume.

## Acceptance scenarios

These cases define the delivery target. Cases marked **planned** depend on a feature still in development.

| ID | Scenario | Required result |
| --- | --- | --- |
| A01 | Sync all supported harnesses | Codex, Claude Code, Pi and Antigravity sessions are readable through the CLI and API. |
| A02 | Two clients share the instance key | Both see the same sessions, counts, artifacts and exports. |
| A03 | Retry after a lost response | Identical bytes yield the current receipt with `unchanged: true`, even with the earlier version token. |
| A04 | Network outage and client restart | Local originals survive and pending snapshots recover without duplicate acceptance. |
| A05 | An active transcript has an incomplete tail | Sync captures complete lines and picks up the completed tail later. |
| A06 | A file grows, then changes earlier bytes | The append keeps the generation. The rewrite preserves the previous generation. |
| A07 | Local file disappears or is archived | Accepted originals remain available and proven copies retain their provenance. |
| A08 | Unsupported record or missing parent | Reject an unsupported file before storage. Record missing inherited links explicitly. |
| A09 | Claude subagent reuses its parent’s native ID | Source, agent, tool links and usage stay distinguishable. |
| A10 | Pi branches or Codex compacts or rolls back | Historical branches and structural events remain available. |
| A11 | Embeddings unavailable | Core sync, reads and keyword search work. Vector requests report the provider/profile error. |
| A12 | Change embedding model or profile | Isolate vector spaces and expose coverage and backfill progress. |
| A13 | Rotate the instance key | Old credentials fail and updated clients regain full access. |
| A14 | Delete a session and resync (**planned**) | Suppression prevents reupload and preserves the local harness file. |
| A15 | Restore a backup | Recover catalog, originals, exports and client sync. Derived indexes can be rebuilt. |
| A16 | Read via CLI, SDK or an agent | The same API, access, filters and errors apply. |
| A17 | Use a missing or incorrect key | Every data route returns 401. Health, readiness and static OpenAPI remain public. |
| A18 | Start outside a project | Eligible sessions sync unassigned and remain searchable. |
| A19 | Assign, replace or clear projects (**planned**) | Only catalog associations and filter results change. |
| A20 | Append to a labeled session | Content updates and manual labels persist. |
| A21 | Reclassify during change-feed consumption (**planned**) | Consumers see previous and current associations without duplicate sessions. |
| A22 | A later file fails in a sync pass | Earlier receipts remain checkpointed. Retain retryable snapshots and report permanent rejections. |
| A23 | Upload invalid bytes or native records | Reject before storage and preserve the prior accepted state. |
| A24 | A useful procedure is a side exchange on another topic | Search finds the exchange and the agent uses it to complete a fresh task. |
| A25 | A held-out review has a redundant wrapper and a necessary retry | Cite independent decisions and apply the simplification rule and its exception to the respective cases. |
| A26 | Survey a corpus with duplicates (**planned**) | Return the fixture’s count and denominator with coverage. |
| A27 | Research across sessions | Search and open originals on their branches. Planned timelines, briefings and reviewed memories link to their sources. |
| A28 | Three teammates use different workstations | Shared procedures can come from any teammate. Personal and workstation questions use the appropriate member and device. |
