# Build and run SessionDB

## Build

Install the pinned Rust toolchain, a C/C++ compiler, CMake and pkg-config. From the repository root, build the server and CLI. [Toolchain](../rust-toolchain.toml)

```sh
cargo build --locked --workspace --bins
export PATH="$PWD/target/debug:$PATH"
```

## Local services

The Docker Compose profile starts PostgreSQL and SeaweedFS on loopback, with persistent volumes and generated local credentials. Start the dependencies, load the environment and initialize the catalog.

```sh
./dev/up
set -a
source .env
set +a
sessiondb-server --config dev/server.toml migrate
sessiondb-server --config dev/server.toml
```

In a second terminal at the repository root, connect the CLI. The development environment supplies the shared key.

```sh
export PATH="$PWD/target/debug:$PATH"
set -a
source .env
set +a
sessiondb connect http://127.0.0.1:58080
```

## Try synthetic sessions

Register one fixture directory to keep the example separate from your own history. Copy the IDs returned by `sessions list` and `sessions messages` into subsequent commands.

```sh
example_root="$(mktemp -d)"
cp fixtures/native/codex/home-tools.jsonl "$example_root/"
sessiondb sources add --harness codex --root "$example_root"
sessiondb sync
sessiondb sessions list --harness codex
sessiondb sessions messages SESSION_ID --json
sessiondb messages content MESSAGE_ID --json
sessiondb sessions export SESSION_ID --format native --output session.zip
```

For Claude, Pi or Antigravity, register a directory of accepted fixtures for that harness (placing Antigravity snapshots at `<conversation_id>/.system_generated/logs/transcript_full.jsonl`). The full fixture tree also contains rejection cases. The client skips unfinished `.jsonl.part` files. [Fixture guide](../fixtures/README.md)

Stop the development dependencies with this command. Compose retains the volumes.

```sh
docker compose --env-file .env -f dev/compose.yaml down
```

## Local hybrid search

Use a pgvector image matching your PostgreSQL major version. With the development environment loaded, enable the extension and provision the vector tables.

```sh
SESSIONDB_DEV_POSTGRES_IMAGE=pgvector/pgvector:0.8.2-pg18-trixie ./dev/up
docker compose --env-file .env -f dev/compose.yaml exec postgres psql -U sessiondb -d sessiondb -c 'CREATE EXTENSION IF NOT EXISTS vector'
sessiondb-server --config dev/server.toml migrate
```

Start the server, enable an embedding profile, then try `sessiondb search --mode hybrid -- "a past decision"`. [Embedding setup](search-and-embeddings.md#configure-semantic-and-hybrid-search)

## Existing infrastructure

Point the server at PostgreSQL and an existing S3 bucket. For AWS instance/task roles, omit the custom endpoint and both static S3 variables. Custom endpoints can use path-style addressing. [Server configuration](operations.md#configuration-and-credentials)

For direct HTTP over Tailscale, set `public_url` to the tailnet hostname (for example, `http://sessions.internal:6767`). Bind `listen` to the private interface or firewall port 6767 to the tailnet. Use an external TLS terminator for HTTPS.

For an older development `.env`, rename `SESSIONDB_DEV_S3_ACCESS_KEY` to `SESSIONDB_S3_ACCESS_KEY_ID` and `SESSIONDB_DEV_S3_SECRET_KEY` to `SESSIONDB_S3_SECRET_ACCESS_KEY`, preserving the existing values and volumes.

## Release the client

Pushing an annotated `v*` tag triggers [`.github/workflows/release-client.yml`](../.github/workflows/release-client.yml), which packages and verifies Linux x86-64 (`x86_64-unknown-linux-gnu`) and macOS Apple Silicon (`aarch64-apple-darwin`) archives with `scripts/package-client` and publishes them alongside `SHA256SUMS` via `scripts/publish-client-release`.

To build and publish manually instead with an authenticated GitHub CLI, use a new client version and matching tag for every release, including skill-only updates. Run the checks below on the release commit. On each target Linux or macOS machine, package the same checkout.

```sh
tag="v$(cargo metadata --locked --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "sessiondb-cli") | .version')"
target="$(rustc -vV | sed -n 's/^host: //p')"
scripts/package-client "$target" "target/dist/$tag" "$tag"
```

The packager builds the CLI, unpacks the archive, checks the binary version and installs the bundled skill into a temporary home. Include client setup files in the archive and update them through `scripts/install-harnesses`. The installer must handle retries. [Packager](../scripts/package-client)

On the publishing machine, set `tag` to the same release tag and collect the archives and their `.sha256` files in `target/dist/$tag`. A single platform is sufficient.

```sh
git tag -a "$tag" -m "SessionDB client $tag"
git push origin "refs/tags/$tag"
GH_REPO=mitchwolfe1/sessiondb scripts/publish-client-release "$tag" "target/dist/$tag"
```

The publisher checks the remote tag and archive digests, uploads the assets and `SHA256SUMS` to a draft, then publishes it. If interrupted, retry with the same archives. SemVer prereleases are marked on GitHub. [Publisher](../scripts/publish-client-release) · [GitHub Releases](https://github.com/mitchwolfe1/sessiondb/releases)

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo doc --locked --workspace --no-deps
```

Build the executables before running the Docker integration tests. They use disposable PostgreSQL and S3 services, synthetic transcripts and a deterministic embedding provider.

```sh
cargo build --locked --workspace --bins
cargo test --locked -p sessiondb-cli --test end_to_end -- --ignored
```

On Linux with a systemd user manager and Docker, also exercise the login service. The test creates and removes its own temporary unit.

```sh
cargo test --locked -p sessiondb-cli --test background_service -- --ignored
```

Check the installer, browser fixture and documentation.

```sh
python3 scripts/test_install_harnesses.py
python3 -m unittest discover -s dev/evals/browser
uv run --with pyyaml --with openapi-spec-validator --with jsonschema python scripts/check-contracts.py
npx markdownlint-cli2
```
