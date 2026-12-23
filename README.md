# SessionDB

**Shared, searchable memory and topical docs for coding agents.**

SessionDB syncs transcripts from **Codex, Claude Code, Pi, and Antigravity** into a shared database, lets agents search past work on demand with citations to the original exchange, and reflects on past sessions to maintain wiki-linked topical documents. Access everything from the CLI, HTTP API, Rust SDK, or web viewer.

[Get started](#get-started) · [How it works](#how-sessiondb-solves-it) · [Documentation](docs/README.md) · [Releases](https://github.com/mitchwolfe1/sessiondb/releases)

## The problem

Engineers do more of their work inside coding-agent harnesses. One person across machines—or a team across shared codebases—can generate dozens to hundreds of sessions a day: debugging incidents, working out environment quirks, ruling out dead ends, and making design trade-offs.

Yet every new session starts from scratch. An agent can spend an hour proving why an approach fails, only for the next session—in another harness, on another machine, or on a teammate's laptop—to hit the same dead end or ask you to re-explain a decision.

Existing memory approaches break down:

- **Instruction files (`AGENTS.md`, `CLAUDE.md`) drift.** When a workflow or command changes, every new session inherits outdated instructions until someone edits the file by hand.
- **Agent-written notes (`MEMORY.md`, fact graphs) guess ahead of time.** An agent writing notes has to predict what a future task will need before it exists. Keep too little and the failed experiment or reasoning behind a decision disappears. Capture too much and you burn tokens, bloat context, and risk compounding mistakes when summaries replace ground truth.
- **Session logs stay siloed and fragmented.** Your harnesses already record the ground truth—the prompt, corrections, failed commands, and the output that confirmed the fix—in sequence. Left on disk, that history is locked to one tool and one machine. Even when searchable, understanding a subsystem or workflow still means piecing together fragments across dozens of sessions.

## How SessionDB solves it

SessionDB turns the session history your harnesses already produce into a three-layer memory system—keeping raw transcripts as ground truth, with search and topical docs layered on top.

```mermaid
flowchart LR
    subgraph Workstations
        H["Codex · Claude Code · Pi · Antigravity"]
        C["sessiondb CLI & Sync Watcher"]
        V["Web Viewer (loopback)"]
        H -->|"transcripts"| C
        C -.->|"search & topical docs"| H
    end

    subgraph Server["SessionDB Server"]
        API["HTTP API"]
        S3[("S3 Storage: Raw Originals")]
        PG[("PostgreSQL + pgvector: Catalog, Search & Docs")]
        AI["Embeddings & Reflection"]
        API --> S3
        API --> PG
        AI <--> PG
    end

    C <--> API
    V <--> API
    SDK["Rust SDK & HTTP Clients"] <--> API
```

1. **Raw session archive (ground truth).** Sync captures transcripts, rewrites, branches, subagents, tool calls, and artifacts from Codex, Claude Code, Pi, and Antigravity. Originals are never overwritten or summarized away.
2. **On-demand search.** When a task needs context, an agent searches past exchanges instead of loading a wall of notes. Keyword search works out of the box on PostgreSQL, and `pgvector` adds semantic and hybrid search. Every hit links to the original message so the agent can read the branch, check whether the earlier attempt worked, and cite the source.
3. **Topical documents.** Scheduled reflection summarizes sessions and maintains a wiki-linked (`[[slug]]`) graph of domain and workflow docs with backlinks and revision history. Claims cite `/messages/<uuid>` originals, giving agents orientation across dozens of sessions without losing provenance or poisoning raw memory.

## Capabilities

### Multi-harness sync and agent skill

One CLI covers **Codex, Claude Code, Pi, and Antigravity**:

- **Store discovery:** `sessiondb sources add --detect` finds existing harness stores and picks up new or sibling stores as they appear.
- **Background sync:** Runs as a login service (`systemd` on Linux, `LaunchAgent` on macOS) with per-file checkpoints, append/rewrite tracking, and self-updating releases.
- **Agent skill:** `./scripts/install-harnesses` installs the SessionDB skill for each detected harness so agents know when to check topical docs, search past exchanges, resolve conflicting sources, and cite message URLs. [Agent integration](docs/integrations.md#on-demand-agent-lookup) · [Sync guide](docs/sync.md)

### Search built for agents

```sh
# Keyword search with the first hit expanded on its branch
sessiondb search --open-first -- "webhook retry"

# Hybrid keyword + semantic search
sessiondb search --mode hybrid --open-first -- "Why did one payment create two invoices?"

# Scope by teammate, your devices, this machine, or tool output
sessiondb search --member ada -- "retry policy"
sessiondb search --mine --mode hybrid -- "deploy checklist"
sessiondb search --local --open-first -- "browser connection"
sessiondb search --include-tools -- "exit code 137"
```

- **Branch context and outcomes:** `--open-first` opens the top hit on its branch and checks for a later user reply (or reports outcome unknown), so agents avoid repeating a rejected approach.
- **Prior-work filtering:** Excludes the active conversation thread and ranks harness-injected instructions below real exchanges (use `--include-current` or `--origin harness` to inspect them).
- **Scoping:** Filter across the archive, one teammate (`--member`), your work across devices (`--mine`), this machine (`--local`), or by harness, role, tool name, project, and time range. [Search and embeddings](docs/search-and-embeddings.md)

In trials where fresh agents had to find a browser-connection procedure buried in earlier history, agents with SessionDB succeeded **6/6** times versus **4/6** without history—cutting median time by **56%**, tool calls by **73%**, and total tokens by **72%** on solved tasks. See the [browser eval](dev/evals/browser/README.md#astra-with-a-history-off-control) and [known limitations](docs/known-limitations.md) for cases where retrieval alone falls short.

### Topical documents and reflection

When a project spans dozens of sessions, searching one hit at a time misses the big picture. SessionDB runs a two-speed reflection loop against any OpenAI-compatible LLM endpoint:

- **Hourly pass:** Summarizes idle sessions and applies surgical edits to matching docs.
- **Weekly pass:** Reviews recent summaries alongside the topic graph to create docs for emerging areas, split overloaded topics, deduplicate overlap with `[[slug]]` wiki links, and re-synthesize active docs.
- **Provenance and revisions:** Every `/messages/<uuid>` citation is checked against PostgreSQL before saving, every edit writes a revision, and raw transcripts stay untouched. Docs can also be created and edited by hand via CLI or API without an LLM.

```sh
sessiondb docs list
sessiondb docs list --q "review queue"
sessiondb docs show review-queues
sessiondb docs revisions review-queues
sessiondb reflection status
```

Agents read a briefing first to orient themselves, follow `[[slug]]` links to related topics, and open cited exchanges before acting. [Reflection guide](docs/reflection.md) · [ADR 0028](docs/decisions/0028-reflection-and-topical-documents.md)

### Web viewer

SessionDB serves a read-only web viewer at `http://127.0.0.1:6768` whenever `sessiondb sync --watch` is running, or on demand via `sessiondb viewer` (`sessiondb ui`).

- Browse sessions grouped by recency across harnesses, members, and devices.
- Search in keyword, semantic, and hybrid modes with grouped tool calls and syntax-highlighted code.
- Read **Topical Docs** with `[[slug]]` links, backlinks, and revision history.
- Open message citations in the browser without putting API keys in browser storage.

### Privacy controls

Connecting lets you search right away; syncing your sessions is opt-in. Because the first sync uploads existing transcripts and everyone with the instance key shares the collection, set exclusions **before your first sync**:

```sh
# Skip existing and future sessions launched in these directories (and subdirectories)
sessiondb sync exclude ~/personal ~/work/confidential

# Start a private session in any directory using an isolated store
sessiondb private -- codex   # also supports claude and pi; use sync exclude for Antigravity
```

Transcripts uploaded before an exclusion is set remain in the archive. [Local privacy](docs/sync.md#local-privacy)

## Get started

### Connect a workstation

Download a Linux x86-64 or macOS Apple Silicon release from [GitHub Releases](https://github.com/mitchwolfe1/sessiondb/releases) (or build from source), install the harness skill, and connect:

```sh
./scripts/install-harnesses
sessiondb connect https://sessions.example.com --member ada

# Optional: exclude directories before sharing transcripts
sessiondb sync exclude ~/personal

# Detect harness stores and start the sync service (+ web viewer)
sessiondb sources add --detect
sessiondb sync install
sessiondb sync status
```

Start a fresh Codex, Claude Code, Pi, or Antigravity session to load the skill. See the [workstation setup guide](docs/cli.md#set-up-a-teammate) for details.

### Self-host a server

SessionDB runs as one server on standard infrastructure:

- **PostgreSQL** for the catalog, keyword search, topical docs, and `pgvector` semantic/hybrid search.
- **S3-compatible storage** (AWS S3, SeaweedFS, MinIO) for raw originals and artifacts.
- **OpenAI-compatible endpoints** for embeddings and reflection.

Every `/v1` route uses bearer auth with one shared instance API key—no user accounts or per-session ACLs. Access everything through the CLI, HTTP API ([OpenAPI](docs/openapi.yaml)), Rust SDK (`sessiondb-client`), and native ZIP exports (`sessiondb sessions export`).

See [Build and run](docs/development.md#local-services) for a local Docker Compose stack, or [Operations](docs/operations.md) for deployment, migrations, backups, and key rotation.

## Documentation

| Topic | Guide |
| --- | --- |
| Install, connect, and CLI usage | [CLI and Rust SDK](docs/cli.md) |
| Harness stores, sync, updates, and privacy | [Sync guide](docs/sync.md) |
| Keyword, semantic, and hybrid search; embeddings | [Search and embeddings](docs/search-and-embeddings.md) |
| Reflection, topical docs, and `server.toml` config | [Reflection guide](docs/reflection.md) |
| Agent skill installer and exports | [Integrations and formats](docs/integrations.md) |
| HTTP endpoints, OpenAPI spec, and data model | [HTTP API](docs/api.md) · [OpenAPI](docs/openapi.yaml) · [Data model](docs/data-model.md) |
| Architecture, deployment, and operations | [Architecture](docs/architecture.md) · [Build and run](docs/development.md) · [Operations](docs/operations.md) |
| Implementation status, evals, and known limitations | [Implementation status](docs/implementation.md) · [Browser eval](dev/evals/browser/README.md) · [Known limitations](docs/known-limitations.md) |
| Docs index and contributing | [Documentation guide](docs/README.md) · [Contributing](CONTRIBUTING.md) |
