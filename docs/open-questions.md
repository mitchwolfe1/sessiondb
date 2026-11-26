# Implementation decisions and follow-ups

## Open work

| ID | Follow-up |
| --- | --- |
| Q07 | Verify additional binary targets and settle SDK publication and licensing for distribution. |
| Q10 | Benchmark ranking, indexing capacity and the need for approximate vector indexes on representative workloads. |

## Resolved decisions

| ID | Decision |
| --- | --- |
| Q01 | Rust 1.94.1 with a committed toolchain and lockfile. [Reference stack](validation/reference-stack.md) |
| Q02 | One required instance API key with shared full access. [Authentication](authentication.md) |
| Q03 | Server-only S3 and synchronous, per-file uploads. [ADR 0014](decisions/0014-sessions-and-synchronous-files.md) |
| Q04 | Fifteen baseline HTTP operations. The server advertises its implemented capabilities. [First build](first-build.md) |
| Q05 | A 256 MiB default file limit, no automatic expiry for accepted originals, and periodic orphan cleanup. [Retention](operations.md#retention-and-deletion) |
| Q06 | Optional provider-backed embeddings, exact pgvector search, hybrid ranking and coverage reporting. [Search](search-and-embeddings.md) |
| Q08 | Synthetic, schema-checked native cases and adapter comparisons. [Fixtures](../fixtures/README.md) |
| Q09 | Historical messages, explicit branch ancestry, inherited relations and native ZIP export. [Content model](normalized-content.md) |
| Q11 | Collection from selected stores with optional launch-directory exclusions. Project labels are independent. [Project associations](project-associations.md) |
| Q12 | Eleven baseline domain tables, one full message content value and client-owned collection. [Data model](data-model.md) |
