# Architecture

The workstation CLI reads native transcripts and sends snapshots to the HTTP API. PostgreSQL holds normalized messages, session metadata and search indexes. S3-compatible storage holds immutable originals and artifacts.

## System boundary

```mermaid
flowchart LR
    H[Native harness stores] --> C[CLI and sync client]
    C --> A[SessionDB HTTP API]
    U[SDK and application clients] --> A
    A --> P[(PostgreSQL catalog)]
    A --> S[(Immutable S3 originals and artifacts)]
```

## Rust workspace

| Package | Responsibility |
| --- | --- |
| `sessiondb-types` | Public resources, requests, responses and API errors. |
| `sessiondb-adapters` | Harness discovery metadata and native record normalization. |
| `sessiondb-client` | Async HTTP, bearer authentication, multipart uploads, downloads and pagination. |
| `sessiondb-viewer` | Read-only loopback web viewer serving HTML transcripts and search over `sessiondb-client`. |
| `sessiondb-cli` | User commands, source selection, snapshots, checkpoints and background sync. |
| `sessiondb-server` | Authenticated API, ingestion, catalog reads, storage, search and cleanup. |

The workspace uses Rust 2024 with Rust 1.94.1, Tokio, axum, serde, SQLx, reqwest, clap, tracing and the AWS S3 SDK. Public clients depend on transport types. The server owns its database types. [OpenAPI](openapi.yaml) · [Reference stack](validation/reference-stack.md)

## Request execution

1. Authenticate and verify one file’s metadata, size and digest. Return the current receipt for identical accepted bytes.
2. Parse every native record. Invalid input returns HTTP 400 before object registration.
3. Register fresh object keys, then upload the original and artifacts. S3 calls run outside database transactions.
4. Recheck the file version. Commit the generation, session data and derived keyword index together, or return `409 version_conflict` for a stale write.
5. Return the HTTP 200 receipt. The client checkpoints that file and can retry a lost response. [Upload contract](sync.md#one-file-http-contract)

## Consistency and cleanup

A verified append advances the snapshot within the same generation. A rewrite retains the earlier generation. The server derives previews and content URLs from full messages at read time. Cleanup removes unreferenced object rows, then deletes the associated S3 keys. Never-reused keys protect a later upload from a delayed deletion. [Data model](data-model.md)

## Retrieval

PostgreSQL uses a GIN index over branch-specific exchange segments. With an embedding profile enabled, a background worker embeds changed segments and member passages. Hybrid search combines keyword ranks and exact pgvector cosine ranks, then returns an excerpt linked to an original message. [Search and embeddings](search-and-embeddings.md)
