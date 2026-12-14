# Automatic sync

`sessiondb sync` uploads new and changed sessions once. `sessiondb sync --watch` repeats the scan, waiting 60 seconds after each pass by default. For automatic startup at login, use `sessiondb sync install`. [Team setup](cli.md#set-up-a-teammate)

## Sources and capture

| Harness | Default stores |
| --- | --- |
| Codex | `sessions/` and `archived_sessions/` under `$CODEX_HOME` or `~/.codex` |
| Claude Code | `projects/` under `$CLAUDE_CONFIG_DIR` or `~/.claude` |
| Pi | `$PI_CODING_AGENT_SESSION_DIR`, or `sessions/` under `$PI_CODING_AGENT_DIR` (default `~/.pi/agent`) |
| Antigravity | `$ANTIGRAVITY_APP_DATA_DIR/brain`, `~/.gemini/antigravity-cli/brain` and `~/.gemini/antigravity/brain` (collects only `transcript_full.jsonl`) |

Select an explicit store with `sources add --harness HARNESS --root PATH`. A source records the harness, root, device and optional collecting member. On each pass, the watcher checks the member configured for its server. A conflicting label stops uploads from that store.

The client captures JSONL through the last complete newline. An unfinished tail waits for the next pass. A complete malformed record rejects the file. Sync includes supported parent and subagent files and allowlisted artifacts. Local file removal leaves accepted history on the server.

## Local privacy

These controls require client **v0.4.0 or later**. Set exclusions before the first upload.

```sh
sessiondb sync exclude ~/personal ~/work/confidential
sessiondb sync exclude                         # List rules
sessiondb sync include ~/personal              # Allow backfill again
sessiondb private -- codex                     # Also supports claude and pi
```

Directory rules apply to the recorded **launch directory** and its descendants, across all servers configured on the workstation. Changing directories mid-session has no effect. For Antigravity, the client resolves workspace directories from sibling store metadata (`conversation_summaries.db`, `history.jsonl` and subagent descriptors) and excludes the conversation if any attached workspace matches a rule. For a symlink, the client saves both its path and its current target. With any exclusions set, files with an unknown launch directory wait locally.

Rules cover backfills, appends, rewrites and pending retries. An excluded pending snapshot stays local until eligible or replaced by an eligible rewrite. The watcher checks for edits before each upload. Requests already in flight can finish, and uploaded originals remain accessible. For a manual upgrade, stop the old watcher, replace the CLI, save your rules, then run `sessiondb sync install`.

`private` launches Codex, Claude Code or Pi in its own `.sessiondb-private` transcript store, which sync always skips. Launch it again to access private history. Codex and Claude can reuse file-based credentials and common settings. A profile-specific keychain may need a separate login. Pi keeps its normal settings. Antigravity (`agy`) does not currently expose an isolated transcript-store override without redirecting `HOME`, so `sessiondb private` refuses it; use `sessiondb sync exclude` for Antigravity privacy. [Local collection decision](decisions/0025-local-sync-exclusions.md) · [Antigravity decision](decisions/0027-antigravity-harness.md)

## Background service

| Command | Effect |
| --- | --- |
| `sessiondb sync install` | Start now and at future logins. Reinstall to change the pinned server or executable. |
| `sessiondb sync status` | Show service state, last pass, checkpoints and pending files. |
| `sessiondb sync logs --follow` | Follow the user journal on Linux or `sync.log` in the state directory on macOS. |
| `sessiondb sync stop` / `start` | Stop for this login or restart the installed watcher. |
| `sessiondb sync uninstall` | Remove the login service. Local state and accepted history are retained. |

Linux uses the systemd user unit `sessiondb-sync.service`. macOS uses the LaunchAgent `io.sessiondb.sync`. Each explicit `--state-dir` has its own service and lock. Use that directory when managing it. The service pins its server, config, executable and timeout, and reads the saved key unless overridden by its environment.

The watcher reloads source roots and interval settings on each pass. It reuses digests for files with unchanged identity, size and modification/change times. A changing file waits for the next pass. It refreshes the remote listing after a source sync-time change, a recovered upload, or 15 minutes. One-shot sync reconciles the full store.

## Client updates

Each sync checks for a newer stable release with an archive for its platform. The updater verifies `SHA256SUMS` and the executable version, runs the bundled harness installer, replaces the executable atomically and resumes with the same settings and checkpoints. Start a fresh agent session to load updated instructions. [GitHub Releases](https://github.com/mitchwolfe1/sessiondb/releases/latest)

Keep the installation directory writable by the user. An unavailable or failed update is reported on stderr. Sync proceeds and checks again next pass. Set `auto_update = false` under `[sync]` to pin a version.

To upgrade from v0.1.0, install v0.2.0 or later at the same binary path, run its harness installer and restart the watcher with `sessiondb sync install`. For a manual rollback, pin updates first and remove config keys the older binary cannot read, including `auto_update` on v0.1.0. A skill-only release also needs a new client version.

## One-file HTTP contract

`POST /v1/sources/{source_id}/files` takes two ordered multipart parts.

1. `metadata` contains JSON with source-relative `path`, exact `byte_length`, lowercase SHA-256, `expected_version` and optional initial `project_ids`. Set `expected_version` to JSON `null` for a new path. [Example](examples/file-upload.json)
2. `file` contains the native JSONL snapshot as `application/x-ndjson`.

The API validates length, hash and every record before storing originals or artifacts. HTTP 200 confirms the catalog commit for that file and returns `file`, `session_ids` and `unchanged`. Checkpoint each receipt separately. The server advertises `limits.max_file_bytes`, default 256 MiB. [API contract](api.md#synchronous-file-upload)

## Disconnects and version conflicts

The client saves the exact snapshot before upload. `sync status --json` shows the backlog.

| Outcome | Recovery |
| --- | --- |
| Lost response | Retry the same bytes and metadata with a fresh reader. A matching current size and digest return `unchanged: true`, even with the previous version token. |
| `409 version_conflict` | Refresh the remote file list and reconcile against its current version. |
| `400 unsupported_native_record` | Discard the rejected pending snapshot, record the path and reason, and continue. Watch retries after the prefix or server version changes. One-shot sync retries eligible files every run. |
| `500 internal_error` during upload | Keep the snapshot and its expected version, continue other paths, then retry the saved bytes before a later capture. |
| Authentication failure | Restore a valid key and resume sync. |

One-shot sync exits nonzero on rejection or pending server errors. Its JSON report lists `rejections` and `retryable_errors`. Watch caches rejections by source, path, complete-prefix digest, server origin and version. Inspect them with `sessiondb sync rejected`. After a parser fix with the same server version, use `sessiondb sync retry`.

## Appends and rewrites

Each byte change receives a new version. A verified append preserves the full earlier prefix and keeps the generation ID. A shorter file or changed prefix starts a new generation and retains the old one. Sync preserves catalog titles, tags and projects. Archive moves and proven copies retain their source relationships. [Data model](data-model.md)

## Storage and limits

Only the API contacts S3. It registers fresh object keys before upload and rechecks file versions before catalog publication. Object I/O takes place outside PostgreSQL transactions. Cleanup removes old unreferenced objects. Accepted originals and preserved rewrite generations stay referenced. [Operations](operations.md#retention-and-deletion)
