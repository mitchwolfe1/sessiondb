# Implementation status

`sessiondb --help` lists commands in the installed client. Authenticated `GET /v1/info` reports server capabilities and upload limits. The [OpenAPI contract](openapi.yaml) marks 15 baseline operations and 24 implemented operations.

## Available

| Area | Implemented in this checkout |
| --- | --- |
| Collection | Codex, Claude Code, Pi and Antigravity backfill, one-shot sync, watch mode, Linux and macOS login services, saved snapshots and per-file recovery. [Sync](sync.md) |
| Storage | PostgreSQL catalog, immutable S3 originals and artifacts, preserved rewrites, range reads and orphan cleanup. Unsupported records reject the whole file before storage. [Data model](data-model.md) |
| Reading | Session lists, messages, branches, subagent and inherited-history references, full content, native ZIP exports and a read-only loopback browser viewer served by `sync --watch` and `sessiondb viewer`. [CLI](cli.md#everyday-use) |
| Search | PostgreSQL keyword search, optional pgvector semantic and hybrid search, member/device filters and citations. `--open-first` opens the first hit on its branch and quotes a linked later user reply when available. [Search guide](search-and-embeddings.md) |
| Reflection & docs | Optional provider-backed session summaries, wiki-linked topical documents with `[[slug]]` backlinks and append-only revisions, hourly/weekly reflection loops, `sessiondb docs` / `sessiondb reflection` CLI commands and Topical Docs viewer tab. [Reflection guide](reflection.md) |
| Team access | One shared key, per-server saved credentials, source member and device labels. [Team setup](cli.md#set-up-a-teammate) |
| Distribution | Native client archives, checksums and sync-time updates for the binary, skill and managed harness instructions. [Release procedure](development.md#release-the-client) |
| Operations | Forward migrations, readiness checks, request IDs and optional aggregate metrics. [Operations](operations.md) |

**Release availability.** The v0.7.1 release includes Linux x86-64 and macOS Apple Silicon clients with living topical documents and reflection commands (`sessiondb docs`, `sessiondb reflection`, `sessiondb sessions summary`), updated startup harness guidance and skill metadata for topical docs, the local browser viewer with the Topical Docs tab, session dates, and redesigned conversation view (served automatically by `sync --watch` and `sessiondb viewer`), automatic discovery of newly created harness stores and sibling Antigravity brains during sync, Antigravity harness support, directory exclusions and private sessions. The updated server supports scheduled reflection and wiki-linked topical documents, Antigravity sessions, active-thread exclusion, ranking by message origin and readable previews of long answers. [v0.7.1 downloads](https://github.com/mitchwolfe1/sessiondb/releases/tag/v0.7.1) · [Reflection guide](reflection.md) · [Local privacy](sync.md#local-privacy) · [Prior-work search](search-and-embeddings.md#searching-prior-work)

## Planned

Project administration and matching, session metadata edits and deletion, change feeds, normalized JSONL/STS exports and published server images are pending. Timelines, on-demand briefings and reviewed memories are later retrieval milestones. [Roadmap](roadmap.md)

## Compatibility and validation

Synthetic native fixtures cover the supported record families. Docker tests exercise fresh and upgraded catalogs, scoped search in all three modes, copies, retries, rewrites and recovery. Three separate Codex trials on a synthetic team archive verified named-member, shared-procedure and workstation-specific lookups. [Fixtures](../fixtures/README.md) · [Validation record](validation/first-build.md) · [Browser eval](../dev/evals/browser/README.md#native-sessiondb-pilot)
