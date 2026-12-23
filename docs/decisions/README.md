# Design decisions

Each record preserves the rationale at the time of the decision. Later records identify superseded choices. For available features, see [implementation status](../implementation.md).

| Record | Status | Scope or successor |
| --- | --- | --- |
| [0001 Product direction](0001-product-and-rust.md) | Accepted | Accepted product direction and Rust implementation. See 0013 for access. |
| [0002 Storage and formats](0002-storage-and-formats.md) | Accepted direction | Native originals, PostgreSQL metadata and S3 storage. |
| [0003 Interfaces](0003-interfaces.md) | Accepted direction | CLI, public HTTP API and reusable SDK. |
| [0004 Rust architecture](0004-rust-architecture.md) | Partly superseded | Accepted workspace layout. See 0013 for access and 0014 for request execution. |
| [0005 Search](0005-search.md) | Proposed | Initial retrieval proposal. See 0013, 0014 and 0023 for the implemented design. |
| [0006 Team access](0006-team-access.md) | Superseded | Historical project-bound access proposal, superseded by 0008 and 0013. |
| [0007 Capability focused documentation](0007-capability-focused-documentation.md) | Accepted | Lead with sync, reads and search. See 0013 for shared access. |
| [0008 Collection and project associations](0008-collection-and-project-associations.md) | Partly superseded | Source-based collection and optional project labels. See 0013 and 0025 for later access and collection decisions. |
| [0009 Reference storage and dependencies](0009-reference-storage-and-dependencies.md) | Partly superseded | Reference stack and toolchain. 0014 supersedes staging and finalization. |
| [0010 Authentication](0010-reference-authentication.md) | Superseded | Historical Keycloak/OIDC proposal, superseded by 0013. |
| [0011 Normalized messages](0011-normalized-message-contract.md) | Partly superseded | Typed content, normalization and previews. 0015 supersedes conditional reads. |
| [0012 First build](0012-first-build-scope.md) | Superseded | Historical build scope. 0013 and 0014 revise its operation counts and protocol. |
| [0013 Instance API key](0013-instance-api-key.md) | Partly superseded | One shared collection and key. See 0014 for the catalog and 0016 for transport. |
| [0014 Sessions and synchronous files](0014-sessions-and-synchronous-files.md) | Partly superseded | Synchronous per-file acceptance and recovery. 0015 tightens native validation. |
| [0015 Strict native records and simple reads](0015-strict-native-records-and-simple-reads.md) | Accepted | Validate the whole file before storage. Simple reads and full-content expansion. |
| [0016 HTTP on private networks](0016-http-private-networks.md) | Accepted | HTTP on protected private networks and HTTPS elsewhere. |
| [0017 Fixed secret environment variables](0017-fixed-secret-environment-variables.md) | Accepted | Fixed environment names for database, instance key and S3 credentials. |
| [0018 Native compatibility and deployed upgrades](0018-deployed-native-compatibility.md) | Accepted | Forward migrations and native compatibility for deployed catalogs. |
| [0019 Lossless native JSON payloads](0019-native-json-payloads.md) | Accepted | PostgreSQL JSON for opaque native payloads and control characters. |
| [0020 Connect by URL](0020-connect-by-url.md) | Accepted | Connect by server URL. Pin each source and watcher to its destination. |
| [0021 Save the API key when connecting](0021-connect-stores-client-keys.md) | Accepted | Save verified client keys per origin in private config. |
| [0022 On-demand access to session history](0022-on-demand-history.md) | Accepted direction | Retrieve and cite original exchanges on demand. |
| [0023 Native hybrid search](0023-native-hybrid-search.md) | Implemented | Profile-specific embeddings, exact cosine search and keyword rank fusion. |
| [0024 Team history](0024-team-history.md) | Accepted | Member and device attribution in one shared archive. |
| [0025 Local sync exclusions](0025-local-sync-exclusions.md) | Accepted | Workstation directory exclusions and private harness stores. |
| [0026 Search prior work](0026-search-prior-work.md) | Accepted | Active-thread exclusion and relevance ordering by recorded origin. |
| [0027 Antigravity harness](0027-antigravity-harness.md) | Accepted | Native Antigravity collection, strict normalization, launch-directory exclusion and harness setup. |
| [0028 Living topical documents and reflection](0028-reflection-and-topical-documents.md) | Accepted | Optional provider-backed session summaries, wiki-linked topical documents, and hourly/weekly reflection loops. |

Record a changed decision in a new, linked ADR.
