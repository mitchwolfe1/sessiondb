# SessionDB

Engineers are doing more of their day-to-day work inside coding-agent harnesses. A busy team can generate hundreds of sessions a day, often returning to the same projects and workflows. However, agents tend to make little use of past work, and often end up having to do more work rediscovering information.

Teams use `AGENTS.md` to give agents build commands, coding conventions, and instructions for recurring tasks. As those workflows change, someone has to keep correcting the file. Until they do, every new session inherits the old instructions. Agents can also write down what they learn in files like `MEMORY.md` for preferences and `PAPERCUTS.md` for recurring problems and fixes. Knowledge graphs can connect those notes, and retrieval-augmented generation (RAG) can bring relevant passages into a later session. Deciding what to remember takes judgment and taste. An agent writing notes has to choose which details will matter before it knows what the next task will require. Today’s agents still struggle to make that choice reliably, and every later search of those notes is limited by what they kept. Tuning a memory system to capture finer detail still leaves the agent guessing what will matter later. It burns more tokens writing the notes and contributes to context rot when those notes bring irrelevant details into a future session.

The harness already keeps that history in its local session files. The original request, the corrections you made, the commands that failed, and the output that confirmed the fix are there in sequence. SessionDB syncs sessions from Codex, Claude Code, Pi, and Antigravity into a shared, searchable database. When an agent has a question, it can find the relevant exchange in its own or a teammate’s past work and bring just the evidence it needs into context.

**[Set up your workstation](docs/cli.md#set-up-a-teammate)** to install the history skill for your agents and connect to your team’s archive.

## Search past work

```sh
sessiondb search --open-first -- "webhook retry"
sessiondb search --mode hybrid --open-first -- "Why did one payment create two invoices?"
```

Each hit links to the original message. `--open-first` opens the first exchange on its conversation branch. Keyword search works out of the box. Hybrid search also finds related wording when the server has an enabled embedding profile. [Search guide](docs/search-and-embeddings.md)

Search spans the team. Use `--member ada` for one teammate, `--mine` for your work across devices, or `--local` for this workstation. Add `--include-tools` to find commands and their results. [Browser lookup example](dev/evals/browser/README.md#native-sessiondb-pilot)

## Sync and query sessions

Connecting lets you search immediately. Starting sync shares existing and future sessions from the native stores you select. Everyone with the instance key can read uploaded originals. [Team setup](docs/cli.md#set-up-a-teammate)

The CLI, Rust SDK and HTTP API also let you browse sessions, read messages and export original files. A self-hosted server uses PostgreSQL and S3-compatible storage. [API reference](docs/api.md) · [Run a server](docs/development.md#local-services) · [Documentation](docs/README.md) · [Contributing](CONTRIBUTING.md)

### Exclude directories or start a private session

With client v0.4.0 or later, set directory exclusions **before your first sync**. SessionDB skips existing and future sessions launched in those directories or their subdirectories. The team can still read transcripts uploaded before you set an exclusion.

```sh
sessiondb sync exclude ~/personal ~/work/confidential
```

To keep one conversation private in any directory, launch the harness with `sessiondb private`. It writes the transcript to a separate local store that sync skips. Use `claude` or `pi` in place of `codex` for those harnesses (for Antigravity, use `sessiondb sync exclude`). [Local privacy](docs/sync.md#local-privacy)

```sh
sessiondb private -- codex
```
