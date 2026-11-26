# References

Design sources reviewed November 15, 2026. For tested dependency versions, see the [reference stack](validation/reference-stack.md) and the [workspace lockfile](../Cargo.lock).

## Rust

- Workspace and public API conventions. [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html) · [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)
- Server, CLI, database and HTTP client libraries. [axum](https://docs.rs/axum/latest/axum/) · [Tokio](https://docs.rs/tokio/latest/tokio/) · [clap](https://docs.rs/clap/latest/clap/) · [SQLx](https://docs.rs/sqlx/latest/sqlx/) · [reqwest](https://docs.rs/reqwest/latest/reqwest/)

## APIs and operations

- Wire schemas, HTTP ranges and error responses. [OpenAPI 3.1.1](https://spec.openapis.org/oas/v3.1.1.html) · [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110.html) · [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457.html)
- Object reads, conditional writes and metadata. Verify content with a digest when an ETag has a different meaning. [GetObject](https://docs.aws.amazon.com/AmazonS3/latest/API/API_GetObject.html) · [Conditional writes](https://docs.aws.amazon.com/AmazonS3/latest/userguide/conditional-writes.html) · [Object metadata](https://docs.aws.amazon.com/AmazonS3/latest/userguide/UsingMetadata.html)
- SQL client and vector storage. [psql](https://www.postgresql.org/docs/current/app-psql.html) · [pgvector](https://github.com/pgvector/pgvector)
- Workstation login services. [systemd services](https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html) · [Apple launch agents](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CreatingLaunchdJobs.html)
- Commit format. [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/)

## Sessions and trace interchange

- Native transcript formats. [Codex rollouts](https://github.com/openai/codex/tree/rust-v0.169.0/codex-rs/rollout) · [Codex forks](https://github.com/openai/codex/blob/rust-v0.169.0/codex-rs/thread-store/src/local/paginated_fork.rs) · [Claude sessions](https://code.claude.com/docs/en/sessions) · [Claude directory layout](https://code.claude.com/docs/en/claude-directory) · [Pi sessions](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/session-format.md)
- Transcript and trajectory interchange. [Hugging Face Agent Traces](https://huggingface.co/docs/hub/agent-traces) · [STS format](https://huggingface.co/docs/hub/session-traces-format) · [Harbor ATIF](https://docs.harborframework.com/agents/atif)
- Recorded operation spans and code attribution. [OpenTelemetry GenAI](https://github.com/open-telemetry/semantic-conventions-genai) · [OpenInference](https://arize-ai.github.io/openinference/spec/) · [Agent Trace](https://agent-trace.dev/)
- Evaluating recorded actions and environment outcomes. [Anthropic agent eval guidance](https://www.anthropic.com/research/demystifying-evals-for-ai-agents)

## Design references

Documentation and collection patterns came from [PostgreSQL](https://www.postgresql.org/about/), [MLflow](https://mlflow.org/docs/latest/) and [Vector](https://vector.dev/docs/setup/deployment/roles/). Related products include [Entire Sessions](https://entire.com/features/sessions), [ccusage](https://ccusage.com/guide/all-reports) and [Langfuse](https://langfuse.com/docs/observability/overview).

Earlier designs considered an alternate blob abstraction and OIDC login. [Apache Arrow object_store](https://docs.rs/object_store/latest/object_store/) · [OpenID Connect Core](https://openid.net/specs/openid-connect-core-1_0.html) · [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252.html)
