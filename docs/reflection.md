# Reflection and topical documents

SessionDB can periodically reflect on settled coding-agent sessions and maintain a wiki-style graph of living topical documents inside the shared archive. Topical documents act as an orientation map—explaining what a venture, subsystem, or cross-cutting workflow is, what the team typically does there, and which decisions or caveats currently apply—while linking directly to related documents and original SessionDB messages.

See [ADR 0028](decisions/0028-reflection-and-topical-documents.md) for the architectural rationale.

## How it works

1. **Session summaries** distill each settled session once (after an idle cooldown so in-flight debugging is not summarized prematurely). Each summary captures both *what* was worked on and notable cross-cutting surfaces *used* (such as custom browser bridges, VPN/DNS setups, or MCP connectors).
2. **Hourly fast loop** routes newly summarized sessions against the existing topic directory and applies small, surgical edits to matching topical documents. Sessions that do not match an existing topic stay summarized without creating one-off documents.
3. **Weekly slow loop** scans all recent session summaries (assigned and unassigned) together with the existing topic graph. It births new documents for emerging domains and cross-cutting workflows, splits overloaded topics, deduplicates overlapping sections via `[[slug]]` wiki links, and re-synthesizes active documents so they remain cohesive.
4. **Wiki links and provenance:** Documents link to sibling documents using `[[slug]]` and maintain automatic backlinks (`referenced_by`). Concrete claims cite original SessionDB messages via `/messages/<uuid>`, which the server verifies against stored message IDs before saving. Every update appends an immutable revision.

## Configure reflection in `server.toml`

Reflection is configured directly in `server.toml` (see [server.toml](examples/server.toml)) with any endpoint API key supplied via the fixed `SESSIONDB_REFLECTION_API_KEY` environment variable ([ADR 0017](decisions/0017-fixed-secret-environment-variables.md)):

```toml
[reflection]
enabled = true
base_url = "https://llm.example.internal/v1"
model = "example-model"
reasoning_effort = "none"
temperature = 0.2
timeout_seconds = 180
idle_minutes = 20
fast_interval_minutes = 60
slow_interval_hours = 168
lookback_days = 14
```

1. Run `sessiondb-server migrate --config server.toml` to apply forward migration `0009_reflection_documents.sql`.
2. Set `SESSIONDB_REFLECTION_API_KEY` in the server environment if your OpenAI-compatible endpoint requires Bearer auth, then start or restart `sessiondb-server`.
3. Optionally check status or trigger an immediate bootstrap over recent history:

```sh
sessiondb reflection status
sessiondb reflection run --mode bootstrap --days 14 --wait
```

To switch models, adjust intervals, or pause reflection, edit `[reflection]` in `server.toml` and restart the server. `SESSIONDB_REFLECTION_BASE_URL` and `SESSIONDB_REFLECTION_MODEL` may also override the TOML values from the environment.

## Reading and managing documents

```sh
sessiondb docs list
sessiondb docs list --q "review queue"
sessiondb docs show review-queues
sessiondb docs revisions review-queues
sessiondb reflection runs
```

In the local web viewer (`sessiondb viewer` or `sessiondb sync --watch`), open **Topical Docs** in the sidebar to browse documents, click `[[slug]]` wiki links and automatic backlinks, inspect revision history, and jump straight into cited messages.

## Manual document editing

Topical documents can also be seeded, created, updated or deleted through `sessiondb docs create`, `sessiondb docs update` and `sessiondb docs delete` (or `POST/PATCH/DELETE /v1/docs`) even when `[reflection]` is not configured. Every manual edit records a revision and refreshes outgoing wiki links and backlinks.
