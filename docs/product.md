# Product specification

SessionDB syncs native Codex, Claude Code, Pi and Antigravity transcripts to a shared database. Agents can find prior work on demand, read an exchange on its original branch and cite the message that supports their answer. People and applications use the same CLI, HTTP API and Rust SDK. [Team setup](cli.md#set-up-a-teammate) · [Implementation status](implementation.md)

## V1 scope

| ID | Capability | Scope |
| --- | --- | --- |
| P01 | Shared access | One instance key gives all clients full access. |
| P02 | Native collection | Accept supported native records, including tool calls, results and appends. |
| P03 | Automatic sync | Backfill selected stores and recover pending files across restarts and outages. |
| P04 | Session access | List sessions, follow branches, inspect tool use and export originals. Title/tag edits and normalized exports are planned. |
| P05 | Keyword search | Rank exchanges across the archive and return excerpts linked to the originals. |
| P06 | Optional embeddings | Use a configured provider for semantic and hybrid search, with coverage reported per query. |
| P07 | Interfaces | Versioned HTTP API with OpenAPI schemas, pagination, errors, CLI and SDK. |
| P08 | Original files | Preserve accepted source bytes, earlier rewrite generations and artifact references. |
| P09 | Server deployment | Self-host with PostgreSQL and S3-compatible storage. Document health, migrations, backup and restore. |
| P10 | Harness adapters | Add formats through the discovery and normalization interface. |
| P11 | Administration | Configure storage and rotate the instance key. Session deletion is planned. |
| P12 | Applications | Support agent history lookup, browsers, analytics and evals through the public API. |
| P13 | Projects | Support unassigned sessions and multiple labels. Project administration and matching are planned. |

## Release scope and evaluation

The first server targets Linux, with workstation clients for Linux and macOS. Agents retrieve history when it could help. Dedicated timelines, task briefings and reviewed memories are later milestones. Other future work includes a browser application, native harness resume and additional export formats. [On-demand history decision](decisions/0022-on-demand-history.md) · [Roadmap](roadmap.md)

Measure the path from setup and sync to a useful original exchange. The acceptance scenarios cover freshness, recovery, retrieval, exports and shared access. Benchmark query and indexing performance with representative data before setting capacity targets. [Acceptance scenarios](roadmap.md#acceptance-scenarios)
