# Reference stack validation

On November 16, 2026, disposable services and synthetic data exercised storage and OIDC primitives before application implementation. The tables below record those experiments. Today the server holds S3 credentials, accepts files synchronously and uses an instance-wide key. For application checks, see the [validation record](first-build.md). [Authentication decision](../decisions/0013-instance-api-key.md) · [Ingestion decision](../decisions/0014-sessions-and-synchronous-files.md)

## Historically tested components

| Component | Selected/tested version |
| --- | --- |
| Compiler baseline | Rust 1.94.1, Rust 2024 edition, Linux x86-64 |
| S3 reference | SeaweedFS 4.54 |
| S3 client | aws-sdk-s3 1.159.0, behavior version `v2026_11_10` |
| Identity reference | Keycloak 26.8.2 |
| Browser probe | Chromium through agent-browser 0.22.2, isolated session |
| HTTP/runtime | reqwest 0.13.5 and Tokio 1.54.1 |
| Service/database/CLI | axum 0.8.9, SQLx 0.9.0, clap 4.6.7 |
| Serialization | serde 1.0.229, serde_json 1.0.154 with `arbitrary_precision` and `raw_value` |
| Identity libraries | openidconnect 4.1.0, jsonwebtoken 12.0.0 with the selected crypto backend |

The compatibility crate compiled on Rust 1.94.1 and ran the S3 probe. The historical OIDC dependency also pulled in reqwest 0.12.28.

## Historical reference images

```text
chrislusf/seaweedfs:4.54@sha256:4b42c212543a0acd4c0e675215ecdcaf62a186ef98def76c7e12701871222d15
quay.io/keycloak/keycloak:26.8.2@sha256:c68e286cacd87b942ac1939a0a1481461109d6acd3a57dc496969a319a76bbf0
```

The storage service used a temporary persisted data directory and only a loopback-published S3 port. The identity service used a temporary imported realm and synthetic account. Existing host services and their databases were not used.

## Storage checks

| Check | Result |
| --- | --- |
| Official client with custom endpoint, region, and path-style addressing | Passed |
| Presigned PUT with explicit SHA-256 and returned request headers | Passed |
| HEAD reports the exact stored byte length | Passed |
| Presigned GET round-trips original bytes | Passed |
| Byte-range GET returns the requested source prefix | Passed |
| Conditional create of an existing key | Rejected with `PreconditionFailed`; original bytes remained intact |
| Incorrect SHA-256 payload | Rejected with `BadDigest` |
| Conditional server-side copy | Passed; stale source ETag rejected with `PreconditionFailed` |
| Staging changes after promotion | The accepted copy remained unchanged |
| Restart with the same data directory | Original object remained readable |
| Delete followed by absent-object HEAD | Passed |
| JSON integer beyond u64 survives selected serialization | Passed exact digit round-trip |

The probe used explicit required-only SHA-256 checksum settings and sent every header returned for a signed request. SeaweedFS passed the single-node reference checks with the official AWS SDK. Other providers need the same checks for a compatibility claim. SessionDB manages file generations independently of bucket versioning.

## Superseded OIDC authentication checks

| Check | Result |
| --- | --- |
| Discovery matches the configured issuer | Passed |
| Real browser login and public-client code exchange with S256 | Passed |
| Dynamic loopback port with registered `http://127.0.0.1/callback` | Passed |
| Callback state and ID-token nonce | Passed |
| Missing PKCE / incorrect verifier | Rejected |
| API access token signature and required identity/audience claims | Passed |
| ID token presented as API token | Rejected by audience |
| Wrong API audience/issuer and modified signature | Rejected |
| Expiry check with a real signed token and advanced reference clock | Rejected beyond the 30-second leeway |
| Refresh token exchange | Passed |
| Verified email needed for invitation matching | Present in reference configuration |

A real browser completed login. OAuth errors returned via the callback and Keycloak’s `basic` client scope supplied the subject claim. Python checked JWT signatures and claims with an advanced expiry clock. The Rust libraries compiled in this experiment and were exercised in the later application tests. The issuer used localhost HTTP. [Historical application checks](first-build.md) · [Current authentication](../authentication.md)

## Sources

- [SeaweedFS reference release](https://github.com/seaweedfs/seaweedfs/releases/tag/4.54) and [S3 API](https://github.com/seaweedfs/seaweedfs/wiki/Amazon-S3-API).
- [AWS Rust presigning](https://docs.aws.amazon.com/sdk-for-rust/latest/dg/presigned-urls.html) and [behavior versions](https://docs.aws.amazon.com/sdk-for-rust/latest/dg/behavior-versions.html).
- [Keycloak container/import setup](https://www.keycloak.org/server/containers) and [OIDC endpoints](https://www.keycloak.org/securing-apps/oidc-layers).
- [Keycloak loopback redirect implementation](https://github.com/keycloak/keycloak/blob/26.8.2/services/src/main/java/org/keycloak/protocol/oidc/utils/RedirectUtils.java).
- [openidconnect](https://docs.rs/openidconnect/4.1.0/openidconnect/) and [jsonwebtoken](https://docs.rs/jsonwebtoken/12.0.0/jsonwebtoken/).

For adapter conformance, see the [fixture pack](../../fixtures/README.md) and [application validation](first-build.md).
