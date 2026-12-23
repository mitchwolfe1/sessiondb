# Operations

Run `sessiondb-server` with PostgreSQL and an S3-compatible bucket. The repository supplies a Dockerfile and a local Compose profile. Build the server from source for deployment. [Build and run](development.md) · [Server TOML example](examples/server.toml)

## Deployment topology

Clients send uploads and download originals through the API. Only the server needs storage credentials. Use persistent PostgreSQL and object-store volumes. SeaweedFS 4.54 is the reference S3 service. [Storage validation](validation/reference-stack.md)

The listener serves HTTP. For HTTPS, terminate TLS at a proxy and set `public_url` to the address clients reach. On a private encrypted network, bind HTTP to the private interface or restrict the port with a firewall.

## Configuration and credentials

Pass a TOML file with `--config`. Set `listen`, `public_url` and the `[objects]` endpoint, bucket, region and path style. Environment overrides include `SESSIONDB_LISTEN`, `SESSIONDB_PUBLIC_URL` and `SESSIONDB_S3_ENDPOINT`. `limits.max_file_bytes` defaults to 268435456 (256 MiB).

| Server environment variable | Purpose |
| --- | --- |
| `SESSIONDB_DATABASE_URL` | Required PostgreSQL connection URL. |
| `SESSIONDB_API_KEY` | Required nonempty shared key for every client. |
| `SESSIONDB_S3_ACCESS_KEY_ID`, `SESSIONDB_S3_SECRET_ACCESS_KEY` | Optional static S3 credentials. Set both or omit both to use the standard AWS credential chain. |
| `SESSIONDB_REFLECTION_API_KEY` | Optional Bearer token for the OpenAI-compatible reflection endpoint configured in `[reflection]`. |

Supply secrets through the service environment or a protected environment file loaded by the service manager. Empty or incomplete explicit S3 credentials fail validation. For provider-specific embedding credentials, see [embedding setup](search-and-embeddings.md#configure-semantic-and-hybrid-search). For key provisioning and rotation, see [authentication](authentication.md#provisioning-and-rotation).

## Service behavior

| Endpoint | Check |
| --- | --- |
| `/healthz` | Process is alive. |
| `/readyz` | Catalog and object-store access. Startup checks migrations. Optional embedding availability is independent. |
| `/v1/info` | API version, capabilities and limits. Requires the instance key. |
| `/openapi.yaml` | Public static contract. |
| `/metrics` | Aggregate Prometheus metrics on the optional metrics listener. Restrict access at the network boundary. |

Logs include request IDs, status, latency and bounded error codes. Shutdown drains in-flight requests. Clients can retry saved snapshots after a disconnect. For workstation diagnostics use `sessiondb sync status` and `sessiondb sync logs`. [Background service](sync.md#background-service)

## Migrations and upgrades

1. Stop the API, drain writes and take a consistent backup of the catalog and referenced objects.
2. Run `sessiondb-server --config /path/to/server.toml migrate` with the new build and the deployment’s environment.
3. Start the new server and check `/readyz`. Startup verifies migration versions and checksums. Keep server volumes, client checkpoints and the migration ledger intact.

The initial migration is immutable on deployed instances. Add forward migrations for repairs. [Upgrade decision](decisions/0018-deployed-native-compatibility.md)

| Migration | Upgrade notes |
| --- | --- |
| 0002 | Corrects legacy Codex instruction origins and default titles while preserving manually chosen titles. |
| 0003 | Moves opaque payloads to PostgreSQL `json` to retain escaped NULs. After migration, retry pending files with the original bytes. |
| 0004–0005 | Backfill search passages and exchange vectors, then repack oversized blocks. On large upgrades from 0003, `PGOPTIONS="-c jit=off -c enable_seqscan=off"` can speed up the migration process. Restore normal planner settings when serving. |
| 0006 | Adds embedding profiles and text hashes. To enable vector storage, install pgvector, run `CREATE EXTENSION vector` in the catalog and rerun `migrate`. |
| 0007 | Adds nullable source member labels. Upgrade the server before enabling member attribution on clients. Restart manually upgraded watchers with `sessiondb sync install`. A source label applies to previously accepted sessions. |
| 0008 | Extends `sessions` and `sources` harness checks to allow `antigravity`. Upgrade the server and run `migrate` before registering Antigravity sources. |
| 0009 | Adds `session_summaries`, `topical_documents`, `topical_document_revisions`, `topical_document_links` and `reflection_runs` for scheduled reflection and wiki-linked topical documents. |

## Backup and restore

Stop API writes and orphan cleanup, drain active requests, then take a consistent PostgreSQL backup and copy the referenced objects. Record the restore point and verify each referenced original and artifact exists before resuming service. Keep credentials outside the backup procedure.

Exercise a restore into a clean instance. Verify session reads, original and artifact downloads, native export and a client sync without duplication. Preserve embedding profile settings needed for a rebuild.

## Retention and deletion

Accepted originals and rewrite generations have no automatic expiry. Deleting a local transcript leaves the accepted history available. After an append, an earlier snapshot may become unreferenced. Cleanup removes old unreferenced object rows transactionally and deletes their S3 keys afterward. Fresh keys prevent delayed cleanup from deleting a later upload.

Server-side session deletion and suppression of reuploads are planned. To control future collection on a workstation, use [local privacy](sync.md#local-privacy).

## Capacity and failure visibility

Track upload bytes and latency, rejected files, storage use, cleanup errors and query latency. Keep transcript content and session IDs out of aggregate metric labels. Benchmark against a representative corpus with filters, active sync and the configured vector dimensions.
