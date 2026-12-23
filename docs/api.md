# HTTP API

Send `Authorization: Bearer <key>` on every `/v1` request, including `/v1/info`. All key holders share the collection. Use HTTPS over untrusted networks. Health, readiness and the static contract are public. [Authentication](authentication.md) · [OpenAPI schemas](openapi.yaml)

## Conventions

- Fields use `snake_case`. Resource IDs are UUIDs. Native harness IDs and paths are separate strings.
- Timestamps use RFC 3339 with UTC output. `after` is inclusive and `before` exclusive.
- Lists return `data` and nullable `next_cursor`. The default limit is 50, maximum 200. Search defaults to 3, maximum 50. Continue with the same filters and ordering. Pages can reflect concurrent changes.
- Sessions sort by `updated_at` descending and messages by recorded sequence, with ID tie-breakers.
- Clients ignore unknown response fields and preserve unfamiliar content block types. Unknown request fields are rejected.

## Resource inventory

Paths are relative to `/v1` except the service endpoints below. Planned routes return `501 not_implemented`. In OpenAPI, `x-implemented` identifies each available operation.

### Sessions and search

| Method | Path | Use |
| --- | --- | --- |
| GET | `/sessions` | Filter and list sessions. |
| GET, PATCH, DELETE | `/sessions/{session_id}` | Read a session. Metadata edits and deletion are planned. |
| GET | `/sessions/{session_id}/messages` | Read messages, optionally on one branch. |
| GET | `/sessions/{session_id}/events` | Planned structural-event listing. |
| GET | `/sessions/{session_id}/export` | Download a native ZIP. Normalized JSONL and STS exports are planned. |
| GET | `/messages/{message_id}` | Read a bounded message preview. |
| GET | `/messages/{message_id}/around` | Read a message and its neighbors on one branch. |
| GET | `/messages/{message_id}/content` | Read the full typed content. |
| GET | `/artifacts/{artifact_id}` | Read artifact metadata. |
| GET | `/artifacts/{artifact_id}/content` | Download artifact bytes. |
| POST | `/search` | Rank keyword, semantic or hybrid matches. |

### Sources and file uploads

| Method | Path | Use |
| --- | --- | --- |
| GET, POST | `/sources` | List or register a native store. |
| GET, PATCH | `/sources/{source_id}` | Read a source or set its collecting member. |
| GET, POST | `/sources/{source_id}/files` | List originals or upload one file. |
| GET | `/sources/{source_id}/files/{file_id}/generations` | Planned generation listing. |
| GET | `/sources/{source_id}/files/{file_id}/content` | Download the current or specified `generation_id`. Accepts a byte range. |

### Embedding profiles, reflection, documents, changes and projects

| Method | Path | Use |
| --- | --- | --- |
| GET, POST | `/embedding-profiles` | List or create profiles. |
| GET, PATCH | `/embedding-profiles/{profile_id}` | Inspect, enable or disable a profile. |
| GET, POST | `/docs` | List/search or manually create topical documents. |
| GET, PATCH, DELETE | `/docs/{slug}` | Read, update (with optional `expected_version` CAS) or delete a topical document. |
| GET | `/docs/{slug}/revisions` | List append-only document revision history. |
| GET | `/docs/{slug}/revisions/{version}` | Read a specific document revision including Markdown body. |
| GET | `/sessions/{session_id}/summary` | Read a session's distilled reflection summary. |
| GET | `/reflection/status` | Inspect active `[reflection]` server configuration and summary/document counts. |
| GET, POST | `/reflection/runs` | List recent reflection runs or trigger a `bootstrap`, `fast` or `slow` run. |
| GET | `/changes` | Planned change feed. |
| GET, POST | `/projects` | Planned project listing and creation. |
| GET, PATCH | `/projects/{project_id}` | Planned project reads and edits. |

### Service endpoints

| Method | Path | Use |
| --- | --- | --- |
| GET | `/healthz` | Process liveness. |
| GET | `/readyz` | Catalog and object-store readiness. |
| GET | `/v1/info` | Protected API version, capabilities and limits. |

## Session and message queries

Filter sessions by `member`, exact `device_label`, `harness`, `tag`, `project_id`, `unassigned` and update time. Choose either `project_id` or `unassigned=true`. Session detail includes the collecting source, member (nullable), device, native ID, recorded cwd, title, tags, project IDs, activity times, relationships and message count.

Message lists include all recorded branches. Pass `leaf_id` to follow one leaf’s ancestry. Previews have a 64 KiB encoded content budget. When `truncated` is true, follow `content_url` for the current complete message. Download artifact bytes separately. [Content blocks](normalized-content.md)

## Source attribution

Register a source with an optional `member`. Handles are case-insensitive and returned in lowercase. To claim an unattributed source, send `{"member":"ada"}` to `PATCH /sources/{source_id}`. To correct it, also send the old handle in `expected_member`. Repeating the desired value succeeds. A conflict returns `409 source_member_conflict`.

## Project assignment

`FileUpload.project_ids` may supply existing labels for a newly collected session. An unknown label rejects the upload. Planned session edits replace the entire `project_ids` array. Omission preserves the set and `[]` clears it. [Project associations](project-associations.md)

## Synchronous file upload

Post two ordered multipart parts to `/sources/{source_id}/files`. The JSON `metadata` gives the path, length, SHA-256, expected version and optional project IDs. The `file` part carries raw native JSONL. Include `"expected_version": null` for a new path. [Request example](examples/file-upload.json)

HTTP 200 follows validation, immutable storage and the catalog commit for that file. The receipt contains `file`, related `session_ids` and `unchanged`. Matching current length and digest return `unchanged: true`, including a retry after a lost receipt. Changed bytes with a stale version return `409 version_conflict`. Invalid bytes, malformed parts or unsupported native records leave prior accepted data intact. [Receipt example](examples/file-upload-result.json) · [Sync recovery](sync.md#disconnects-and-version-conflicts)

## Search

Post `query` to `/v1/search`. Default `keyword` mode ranks by distinct matching terms and cover density. It also supports web-search expressions and `sort=newest`. Semantic and hybrid modes use an enabled embedding profile and relevance ordering. [Ranking and coverage](search-and-embeddings.md) · [Request example](examples/search-request.json)

Filters include `member`, `device_label`, `project_ids`, `unassigned`, `harnesses`, `roles`, `origins`, `tags`, `include_tools`, `tool_name`, `after` and `before`. A match needs any selected project, harness, role or origin within its respective list and all selected tags. A tool name or tool role includes tool entries. Time filters use the message timestamp, falling back to session activity.

Servers advertising `searchThreadContext` accept the paired URL parameters `current_harness` and `current_native_session_id`. Optional `current_member` and `current_device_label` narrow active-thread exclusion to matching source bindings. The Rust SDK exposes this as `search_from`. Older servers ignore these URL parameters. Start pagination again after upgrading across the ranking change.

Each hit identifies the original message, block, branch endpoint, collecting source and URL. `GET /messages/{message_id}/around` returns `anchor_id`, ordered `data` and `branch_choices`. Its `before` and `after` counts each default to 2 and accept 0–50. At a fork, pass a descendant `leaf_id` to select the continuation. An unrelated leaf returns 400 and a missing anchor returns 404. Each message has a 2 KiB encoded content budget. Long answers show their opening text and a full-content link. [Response example](examples/search-response.json)

## Exports and objects

`format=native` returns an `application/zip` bundle of original files, artifacts and a manifest identifying related or missing files. Native export includes the recorded branches and rejects `leaf_id`. Range offsets for original downloads address uncompressed bytes. Downloads go through the authenticated API. [Export formats](integrations.md#original-and-normalized-formats)

## Errors and compatibility

Errors use `application/problem+json` with `type`, `title`, `status`, `detail`, stable `code`, `request_id` and optional `instance`. Native parser errors report bounded reasons and record positions. [Problem example](examples/problem.json)

| HTTP | Meaning |
| --- | --- |
| 400 / 401 / 404 | Invalid input (including `unsupported_native_record`), invalid credentials, or missing resource. |
| 409 / 413 / 416 | State conflict, upload too large, or unsatisfiable byte range. |
| 429 / 501 / 503 | Throttling, planned operation, or temporarily unavailable dependency. |

Within `/v1`, optional response fields and new content variants are additive. Changes to field meanings, default ordering or access semantics require an explicit compatibility decision.
