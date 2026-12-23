# CLI and Rust SDK

Use `sessiondb` to search, sync, read and export coding-agent sessions. `sessiondb --help` lists commands in your installed version.

## Set up a teammate

Ask your teammate for the server URL and instance API key. Choose a member handle such as `ada` and use it on all your devices.

### Install

The v0.6.3 release provides Linux x86-64 and macOS Apple Silicon archives. Download the matching archive and `SHA256SUMS` into a fresh directory. Substitute the matching filename for your platform or another release, or build from source if your platform has no archive. The harness installer requires Python 3. [v0.6.3 downloads](https://github.com/mitchwolfe1/sessiondb/releases/tag/v0.6.3)

```sh
export PATH="$HOME/.local/bin:$PATH"
(
  set -e
  archive=sessiondb-v0.6.3-x86_64-unknown-linux-gnu.tar.gz
  awk -v file="$archive" '$2 == file' SHA256SUMS | shasum -a 256 -c -
  tar -xzf "$archive"
  cd "${archive%.tar.gz}"
  mkdir -p "$HOME/.local/bin"
  install -m 755 sessiondb "$HOME/.local/bin/sessiondb"
  ./scripts/install-harnesses
)
```

Keep `~/.local/bin` on your shell's `PATH`. To build from a source checkout, run `cargo install --locked --path crates/cli`, put Cargo's bin directory on `PATH`, then run `./scripts/install-harnesses`. [Build prerequisites](development.md#build)

### Connect and search

Replace the URL and handle below. `connect` prompts for the key, verifies it and saves it for that server. Start a fresh Codex, Claude Code, Pi or Antigravity session to pick up the installed skill.

```sh
sessiondb connect https://sessions.example.com --member ada
sessiondb search --open-first -- "webhook retry"
```

At this point your agents can search the team archive. Sharing your sessions is optional.

### Share your sessions

**The first sync uploads existing transcripts as well as new ones. Everyone with the key can read their originals.** On v0.3.0, select whole native stores.

With client v0.4.0 or later, run `sessiondb sync exclude ~/personal ~/work/confidential` **before** the first upload to exclude those launch directories and their descendants. For a private conversation in any directory, run `sessiondb private -- codex` (also available for `claude` and `pi`; use `sessiondb sync exclude` for Antigravity). [Local privacy](sync.md#local-privacy)

Register the stores you want to share. Add `--device-label work-laptop` to either command to choose a device name, or let the client generate a hostname-based label with a short unique suffix.

| Share | Run |
| --- | --- |
| One work store | `sessiondb sources add --harness pi --root /path/to/work/sessions` |
| All detected stores | `sessiondb sources add --detect` |

Start the watcher and check its status. The first pass starts immediately.

```sh
sessiondb sync install
sessiondb sync status
```

The watcher runs at login on Linux and macOS and checks for client updates on each sync. [Background service](sync.md#background-service) · [Client updates](sync.md#client-updates)

## Everyday use

| Task | Command |
| --- | --- |
| Find a team's procedure | `sessiondb search --mode hybrid --open-first -- "RabbitMQ backlog"` |
| Find one person's work | `sessiondb search --member ada -- "retry policy"` |
| Find a workstation setting | `sessiondb search --local --open-first -- "browser connection"` |
| Include a tool's output | `sessiondb search --tool-name test_runner -- "temporary AND failure"` |
| List your sessions across devices | `sessiondb sessions list --mine` |
| Inspect a session | `sessiondb sessions show SESSION_ID` |
| Read messages in order | `sessiondb sessions messages SESSION_ID --json` |
| Export original files | `sessiondb sessions export SESSION_ID --format native --output session.zip` |
| Open the local browser viewer | `sessiondb viewer` (or `sessiondb ui`) |

Search and session lists accept `--member HANDLE`, `--device LABEL`, `--mine` (your member across devices) and `--local` (your member and device). `sessiondb config show --json` shows the active labels.

Search returns three excerpts by default. Hybrid mode requires an enabled embedding profile. Each hit includes a message URL and a `show_command` for its branch. When the local viewer is enabled (the default), CLI search and follow-up citations point to `http://127.0.0.1:6768/messages/MESSAGE_ID` (served automatically by `sessiondb sync --watch` and `sessiondb viewer`). `--open-first` displays the first original with up to two messages on each side. For the opened exchange it also identifies a linked later user reply or prints “Outcome unknown.” In JSON, `first_context` and `first_followup` appear only when requested and a hit exists. Use `--limit` and `--cursor` for more results. [Search modes and filters](search-and-embeddings.md)

`sessiondb messages show MESSAGE_ID` reads one message. Add `-C N` for both sides, `-B N` for earlier messages or `-A N` for later ones (0–50 each). A direction overrides `-C` on that side. Used alone, it sets the opposite side to zero. At a fork, select a returned child with `--leaf ID`. Passing only `--leaf` opens two messages on each side. `>` marks the anchor. Use `sessiondb messages content MESSAGE_ID` for full content.

The current source build gives long answers a readable opening in context. An updated client identifies its active thread for servers advertising `searchThreadContext`. The server omits that thread and ranks harness-injected instructions below ordinary work. Use `--include-current` or `--origin harness` for an audit. [Searching prior work](search-and-embeddings.md#searching-prior-work)

## Sources and member labels

Handles accept 1–64 ASCII letters, digits, hyphens and underscores, starting with a letter or digit. The client stores your handle per server and applies it to every configured store there, including earlier sessions. On a shared workstation, inspect this client’s roots with `sessiondb config show --json`. `sessiondb sources list` shows the server’s registrations.

To label an offline source, run `sessiondb sources set-member SOURCE_ID ada`. To correct a label, run `sessiondb sources set-member SOURCE_ID ada --from previous-handle` and update the collecting client's handle too.

## Topical documents and reflection

```sh
sessiondb docs list
sessiondb docs list --q "review queue"
sessiondb docs show review-queues
sessiondb docs revisions review-queues
sessiondb sessions summary SESSION_ID
sessiondb reflection status
sessiondb reflection run --mode bootstrap --days 14 --wait
sessiondb reflection runs
```

`sessiondb docs show` prints the full Markdown document (expanding relative `/messages/<uuid>` citations to local viewer URLs when the viewer is enabled) along with outgoing `[[slug]]` links and automatic backlinks. [Reflection guide](reflection.md)

## Configuration

On Linux the config file is `$XDG_CONFIG_HOME/sessiondb/config.toml`, defaulting to `~/.config/sessiondb/config.toml`. Flags take precedence over environment variables, then file settings and built-in defaults. Use `--config` or `SESSIONDB_CONFIG` for another file. [Client TOML example](examples/client.toml)

- `connect URL` selects its positional URL and saves verified keys per origin in `[api_keys]`. Unix config writes are atomic and owner-only (`0600`). `config show` redacts keys.
- `--server` or `SESSIONDB_URL` selects a server for one invocation. Each source and installed watcher keeps its own destination. [Older connection configs](decisions/0020-connect-by-url.md)
- `SESSIONDB_API_KEY` overrides the saved key. An empty override fails authentication. `connect URL --key-stdin` reads a replacement from standard input and takes precedence over the environment. Remove the origin's `[api_keys]` entry to forget its saved key.
- `[sync]` controls `reconcile_interval_seconds` (default 60), `upload_concurrency`, `auto_update` and `auto_detect` (set automatically by `sessiondb sources add --detect` so newly created harness stores are picked up on later sync passes; standard sibling stores such as `~/.gemini/antigravity/brain` alongside `~/.gemini/antigravity-cli/brain` are also discovered automatically). Client v0.4.0 adds `exclude_dirs`. Local SQLite state tracks registrations, pending snapshots and per-file checkpoints. [Sync recovery](sync.md#disconnects-and-version-conflicts)
- `[viewer]` controls `enabled` (default `true`) and `port` (default `6768`). When enabled, `sessiondb sync --watch` serves a read-only loopback web viewer at `http://127.0.0.1:<port>` using the configured server credentials, and CLI search citations emit viewer URLs. Set `enabled = false` to disable the local viewer and emit raw server API URLs instead.

## Output and exit codes

`--json` writes API-shaped data to stdout. Diagnostics go to stderr. Use `--quiet`, `--verbose` or `--timeout` as needed. An otherwise successful command piped to `head` exits cleanly when the reader closes. Exports write to `--output FILE` or stdout with `--output -`.

| Code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | Operational failure, including a sync pass with rejected or retryable files |
| 2 | Invalid usage |
| 3 | Authentication failure |
| 4 | Resource missing |

An interrupted watcher exits with a signal-derived status. `sync status --json` reports its service, last pass, accepted and pending file counts, rejections and state path. Use `sync rejected` to inspect remembered failures and `sync retry` to clear them.

## Rust client crate

Construct `sessiondb_client::Client` with the server URL, API key and timeout. `search(&SearchRequest)` returns ranked hits. `read_around(message_id, &AroundOptions)` follows a branch. `search_from` supplies the active thread for servers that support it. Public resource types live in `sessiondb-types`.

```rust,ignore
pub async fn upload_file<R: AsyncRead + Send + Sync + 'static>(
    &self,
    source: Uuid,
    metadata: &FileUpload,
    reader: R,
) -> Result<FileUploadResult>
```

Supply a fresh reader for each retry. A successful response confirms one accepted file. The SDK reuses HTTP connections and distinguishes transport, API problem and decoding errors. [HTTP API](api.md)
