# Data model

A session contains messages, structural events and artifacts. A source identifies the native store that supplied its files. File generations preserve earlier versions after rewrites, and projects group related sessions.

## Catalog tables

| Table | Stores |
| --- | --- |
| `sessions` | Native identity, collecting source, title, tags, cwd, times, message count and relations. |
| `messages` | Sequence, native and canonical roles, origin, parent ID, typed content, provider metadata and source references. |
| `session_events` | Compaction, context edits, model changes and other native events. |
| `artifacts` | Session-linked media metadata and an object reference. |
| `projects` | Project labels with unique slugs and names. Repository URL administration is planned. |
| `session_projects` | Unique session/project pairs. |
| `sources` | Harness, device, root, optional member and last sync time. Harness/device/root identify a store. |
| `source_files` | Unique source-relative paths, current generation and upload version. |
| `file_generations` | The immutable original object for each generation’s current snapshot. |
| `session_files` | Links between sessions and contributing file generations. |
| `objects` | S3 key, SHA-256, byte length and creation time. |

These eleven tables originate in the [initial migration](../crates/server/migrations/0001_catalog.sql). Forward migrations add derived search tables and source attribution. [Upgrade guide](operations.md#migrations-and-upgrades)

Native message content, provider usage and event payloads use PostgreSQL `json` to preserve strings containing escaped NUL characters. Typed relation and source-reference metadata use `jsonb`. The server builds previews and URLs from the full stored content at read time. [Native JSON decision](decisions/0019-native-json-payloads.md)

## Conversations and native history

A session can span multiple files, and a file can contribute to several sessions. Native IDs may repeat across harnesses, devices or Claude subagents. Source bindings distinguish those records. Byte-identical copies can share a session. Divergent copies keep distinct histories.

`conversation_parent_id` connects messages on a branch. The default view includes alternate branches. A `leaf_id` selects its ancestry. Compaction and rollback are events. Inherited history refers to a bounded parent rollout. [Normalized content](normalized-content.md)

Titles prefer native custom or AI titles, then meaningful user text. Complete Codex instruction and environment envelopes retain their native role with harness origin. Display titles normalize control characters to spaces. Migration 0002 repaired affected default titles while preserving manual titles and original text.

## Collection and projects

A session inherits member and device labels from its original collecting source. Setting a source’s member updates attribution for existing sessions immediately. Project labels are independent of launch directory and access. `project_ids: []` denotes an unassigned session. An upload can supply existing initial project IDs. Appends retain catalog edits. [Project associations](project-associations.md)

## Original files and acceptance

The API verifies and accepts one complete native snapshot per transaction. Proven prefix growth advances the snapshot in its current generation. A changed prefix or shorter file starts another generation. Source references give line and byte ranges in the uncompressed original. S3 keys are recorded before upload so cleanup can identify objects left by an interrupted request. [Sync and recovery](sync.md)

## Search storage

`search_passages` holds text with its original block location. `search_exchanges` groups passages on one branch and stores their full-text vector. File acceptance updates both with the canonical messages. Embedding profiles identify vector spaces. A profile-scoped cache in PostgreSQL holds text digests, pending work and finished vectors when pgvector is enabled. [Search and embeddings](search-and-embeddings.md)

## Reflection and topical documents

Migration `0009_reflection_documents.sql` adds derived tables for optional scheduled reflection on stock PostgreSQL: `session_summaries` (compact per-session digests with cross-cutting surfaces and cited takeaways), `documents` (wiki-linked Markdown briefings with a GIN full-text `search_vector`), `document_revisions` (append-only version history), `document_sessions` (contributing session provenance), `document_links` (resolved `[[slug]]` graph edges powering automatic backlinks) and `reflection_runs` (scheduled and manual run history). Reflection provider and schedule settings live in `server.toml` under `[reflection]`. [Reflection guide](reflection.md)
