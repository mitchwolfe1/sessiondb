# Contributing

SessionDB develops features from documented contracts. Start with the [documentation guide](docs/README.md) and [implementation status](docs/implementation.md).

## Changes

Update the feature spec, CLI examples, API contract and acceptance criteria together. Mark proposals as planned and record architectural choices in a [decision record](docs/decisions/README.md). Use synthetic fixtures and examples.

Sync accepts one supported, valid native file per request. Preserve originals, write-version checks, per-file checkpoints and recovery. For database changes, add a forward migration and test both a fresh catalog and an upgrade with accepted data. [Upload contract](docs/sync.md#one-file-http-contract) · [Native validation](docs/decisions/0015-strict-native-records-and-simple-reads.md) · [Deployed upgrades](docs/decisions/0018-deployed-native-compatibility.md)

Keep public Rust types separate from server database structs. Commit the toolchain and dependency lockfile. For public API changes, update the SDK and include a contract diff. [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)

## Checks and commits

Run the [development checks](docs/development.md#checks), including the Docker suite for sync or search changes. Add integration coverage for meaningful behavior. Use deterministic local embedding tests. For documentation, validate links, fenced examples, JSON/TOML, OpenAPI and whitespace.

Use one [Conventional Commit](https://www.conventionalcommits.org/en/v1.0.0/) per coherent change, such as `feat(sync): collect updates to existing sessions`. Mark breaking changes with `!` or a `BREAKING CHANGE:` footer. In the pull request, identify the requirement, acceptance case and checks run.

When an evaluation exposes a limitation or a retest changes an existing finding, update [Known limitations](docs/known-limitations.md) with the observed behavior and the run or test that demonstrates it.

## Releases

Use Semantic Versioning for released crates and binaries. The `/v1` HTTP namespace has a separate compatibility policy. Publish verified client archives and checksums with upgrade and rollback instructions. Include migrations for server changes. Project licensing is undecided. [Manual client release procedure](docs/development.md#release-the-client)
