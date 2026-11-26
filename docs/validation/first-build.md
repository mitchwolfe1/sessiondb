# Implementation validation

The checks below use synthetic records and disposable services unless otherwise noted. Historical results are grouped by revision. [Run the checks](../development.md#checks)

## Client connections

Terminal checks exercised hidden key entry, reuse of a saved key and replacement after rejection. CLI integration covers piped credentials, environment precedence, origin isolation, redacted output and recovery of older config/state. A rejected connection preserves the saved config. In the Linux login test, changing the CLI’s default server and restarting the watcher retained the watcher’s original destination and roots.

## Reading long answers

A CLI search opened a long Pi answer preceded by a large reasoning block. The first open returned the opening paragraph and full-content link within 2 KiB. Full normalized content and native bytes matched the originals. Unit tests cover escaping, Unicode, headings and block order.

## Searching prior work

PostgreSQL/pgvector tests cover active-thread exclusion in all three search modes, coverage, pagination, instruction audits, copies and the same native ID on another device or harness. With 205 injected messages competing against one prior-work message, each relevance mode returned the original work first.

## Workstation privacy controls

Docker tests cover directory exclusions for all three harnesses, policy changes during backfill, saved retries, public rewrites, withheld appends and a running watcher backfilling after an exclusion was removed. Assertions check original bytes and search results.

On Linux, Codex 0.172.0, Claude Code 2.1.329 and Pi 1.5.0 each ran an ordinary session, a private session and a private fork against a loopback model fixture. Private transcripts went into the private store. Ordinary transcripts stayed byte-identical.

## Background sync

The Linux service test covers login enablement, start/stop, config reload, reinstall and uninstall. Rejections survive restarts and can be retried. Repaired and newly discovered files sync. Scanner tests cover server-version changes, replacement of local files and a restored catalog. Portable launchd tests exercise arguments, lifecycle and rollback with a simulated manager. Live macOS login behavior still needs a macOS host.

## Per-file rejection recovery and native compatibility

A mixed queue recovered after an object-store outage. The CLI reported each rejected path once, exited nonzero, accepted other saved and new files and later accepted a repaired file. A forced catalog error retained its exact pending snapshot for retry.

Codex message and tool-result images produced distinct artifacts and round-tripped the original bytes. Adapter tests cover configuration, agent communication, web actions, Claude metadata and tool references, including malformed inputs. A replayed Claude append reproduced an earlier duplicate primary key. The regression checks stable prefix IDs, distinct replay IDs/anchors, both branches, image references and byte-identical original reads.

## Native compatibility and deployed title repair

At this revision 33 workspace tests, both PostgreSQL/S3 integrations, Clippy, the binary build, contracts and Markdown lint passed. Fresh and upgraded catalogs covered Codex web search, tool definitions, world state and usage, plus Claude modes, permissions, attachments and titles. Migration 0002 repaired instruction-derived titles while retaining manually chosen titles, genuine marker-like user text, roles, IDs, tags and original control characters.

A synthetic Pi tool result containing a NUL reproduced HTTP 500 with PostgreSQL’s `unsupported Unicode escape sequence`. After migration 0003, tool text, provider usage, events and native bytes round-tripped. An unsupported overwrite returned 400 and preserved the prior data. This was a local regression and migration test.

## Fixed credential environment variables

Six affected-package tests, Clippy and the PostgreSQL/S3 integration passed with the canonical database, API and S3 variable names. Cases included missing/empty keys, incomplete S3 pairs and selecting the default credential chain by omitting both S3 variables. The launcher passed shell syntax and Compose config checks. Live cloud-role credentials and startup of the development profile were outside this check.

## Private-network HTTP

Seven affected-package tests and Clippy passed. An authenticated SDK request resolved a private hostname to an isolated listener. The PostgreSQL/S3 suite tested advertised HTTP and HTTPS URLs, regenerated content links and full reads. Contract checks and Markdown lint passed for 45 files. A separate CLI attempt to reach the deployed host returned connection refused.

## Strict-records cutover

Under [ADR 0015](../decisions/0015-strict-native-records-and-simple-reads.md), 21 unit/fixture tests, the Docker integration and workspace Clippy passed. Coverage included whole-file rejection on new paths and overwrites, large integers, branches, artifacts, exports, append/rewrite identity and manual metadata. Two pending files recovered after an outage. An unsupported file could be repaired and retried without losing an earlier checkpoint.

Verified concurrent identical uploads, stale-version handling, complete-prefix capture, watch, SIGINT, restart, backup/restore, content URLs and key rotation. Contract checks covered 31 target operations, 17 implemented operations, 12 API examples, 11 native cases, 13 native files, 35 expected messages and 255 links. Markdown lint covered 44 files. CLI help confirmed the read-revision flag was gone. Production capacity, release containers and additional platforms/providers were outside this revision’s checks.

## Sessions-first synchronous revision

This historical revision predates strict rejection. Ten workspace tests, server Clippy and the server/CLI/SDK integration passed. It tested fresh catalogs, identical concurrent uploads, stale versions, corrupted size/hash and extra multipart parts. At that point unsupported originals could be retained with a parse failure, and malformed tool arguments could produce a partial status. ADR 0015 replaced those behaviors.

Tests covered generations, manual metadata, branch ancestry, related native exports, artifact MIME types, full expansion, conditional revisions and recovery of two pending CLI files. Watch, SIGINT, backup/restore, changed public URLs and key rotation passed. Contract checks covered 31 target operations, 17 implemented operations, 12 examples and 247 links. Markdown lint and CLI help checks passed. [Synchronous-file decision](../decisions/0014-sessions-and-synchronous-files.md)

## Instance-key cutover status

The instance-key build passed Clippy, seven affected-package tests, shell syntax and Compose config checks. The contract suite covered 37 target operations, 20 implemented operations, 13 API examples and all documentation links. Fresh catalog initialization passed after consolidation in `0001_catalog.sql`.

Historical Docker tests verified equal access for two key holders, rejection after rotation, all three native formats, immutable acceptance, appends/rewrites, exports, large content, outage recovery, then-existing worker leases and backup/restore. CLI and credential-store help were inspected. Container release builds and other platforms/providers were outside that cutover. [Instance key decision](../decisions/0013-instance-api-key.md)

## Native formats

The original adapter suite checked ten cases, including integer precision, native tool input, subagents, Pi branches, inherited history, compaction, artifacts and malformed capture. Later additions are documented in the [fixture pack](../../fixtures/README.md). [Adapter tests](../../crates/adapters/tests/fixtures.rs)

## Complete storage and client path

On November 16, 2026, the pre-cutover build ran on Linux x86-64 with Rust 1.94.1, PostgreSQL 18.4, S3-compatible storage and a synthetic OIDC issuer. Historical passing cases included JWT validation, verified-email invitations, revocation, PKCE callbacks, refresh and rejection of identity changes. That build tested signed upload/create/completion, staging changes, corrupt-batch rejection, expired worker recovery, membership-scoped dependencies and conditional revisions. The subsequent cutovers changed those protocols.

Storage and client checks included home-directory sessions, all three harnesses, preserved append metadata and rewrite generations, branches, inline artifacts, range reads and byte-exact native ZIPs. The CLI recovered after an object outage, restarted with saved snapshots, watched complete lines and handled SIGINT. A catalog restore recovered API reads and sync without duplicate uploads. Changing the public URL regenerated content URLs and representation ETags for that build. [Integration suite](../../crates/cli/tests/end_to_end.rs)

## Historical reference provider and container

Chromium, the SDK example and Keycloak 26.8.2 completed a synthetic-owner login and refresh with ID-token checks. The release container ran as a non-root user and passed readiness, capability and browser-login checks against the local PostgreSQL/S3/OIDC stack. [Reference stack](reference-stack.md)

## Historical GitHub Actions results

On November 16, 2026, local checks and `actionlint` passed. The [push run](https://github.com/mitchwolfe1/sessiondb/actions/runs/43948795214) and [manual run](https://github.com/mitchwolfe1/sessiondb/actions/runs/43948918264) both reported `startup_failure` with zero executed jobs or step logs. Action references resolved. The manual run used workflow `420557309`. The push referenced `420557352`, whose record had an empty name, path `BuildFailed` and state `deleted`. GitHub rejected disabling the inactive record. [Related registry reports](https://github.com/orgs/community/discussions/206103)
