# Integrations and formats

The CLI and Rust SDK use the same HTTP API. Applications can use it to browse conversations, search tool output, analyze recorded usage or select sessions for an eval. [API reference](api.md)

## On-demand agent lookup

From an unpacked release or checkout, run the installer with Python 3 available. It detects Codex, Claude Code, Pi and Antigravity from their executables on `PATH` or their user config directories. [Team setup](cli.md#set-up-a-teammate)

```sh
./scripts/install-harnesses --dry-run
./scripts/install-harnesses
```

| Harness | Skill directory | Global instructions |
| --- | --- | --- |
| Codex | `~/.agents/skills/sessiondb` | `$CODEX_HOME/AGENTS.md` or the active `AGENTS.override.md` |
| Claude Code | `$CLAUDE_CONFIG_DIR/skills/sessiondb` | `$CLAUDE_CONFIG_DIR/CLAUDE.md` |
| Pi | `~/.agents/skills/sessiondb` | Active context file in `$PI_CODING_AGENT_DIR`, normally `AGENTS.md` |
| Antigravity | `~/.agents/skills/sessiondb` | Active global rule file, defaulting to `~/.gemini/config/AGENTS.md` |

The default config directories are `~/.codex`, `~/.claude`, `~/.pi/agent` and `~/.gemini/config` (with Antigravity app data in `~/.gemini/antigravity-cli` or `~/.gemini/antigravity`). Start a fresh session after installation. In Codex you can also invoke `$sessiondb` explicitly.

The startup prompt suggests checking living topical documents (`sessiondb docs list` / `sessiondb docs show`) for fast orientation on recurring projects or workflows, and making a focused history search when a request assumes background the agent would have to reconstruct. For an unfamiliar name or piece of jargon that may be specific to the user's work, the agent runs `sessiondb search` with the name or phrase from the request before exploring other projects. The agent verifies facts that may have changed against a current source.

The skill searches the team for shared procedures, a named member for personal decisions, and the local member/device for workstation setup. It opens an original on its branch and cites the message URL. For comparisons, the agent checks independent sessions and competing examples. [Bundled skill](../skills/sessiondb/SKILL.md)

Rerun the installer to add a newly installed harness. It updates managed instructions and existing harness-specific skill copies. It backs up changed skill files and moves legacy `sessiondb-history` installations into `sessiondb-skill-backups/`. Client updates run the bundled installer automatically. [Update behavior](sync.md#client-updates)

## Original and normalized formats

A native ZIP export contains accepted session files, artifacts and a manifest of included or missing dependencies. It preserves source-relative paths and recorded branches. Resuming a session on a different machine depends on the harness.

| Format | Status and use |
| --- | --- |
| Native ZIP | Available through `sessiondb sessions export SESSION_ID --format native --output session.zip`. |
| SessionDB JSONL and Hugging Face STS | Planned normalized exports of selected conversation history. |
| Harbor ATIF | Later trajectory export for evaluation, pending branch and subagent mapping. |
| OpenTelemetry/OpenInference | Later export of recorded operations and timing. |
| Agent Trace | Later links from code ranges and revisions to conversation URLs. |

## SDK and API consumers

Use server-issued IDs and original message URLs. A client has the same instance-wide access as the CLI. The normalized model can be rebuilt from accepted originals as adapters improve. For new harnesses or exporters, see the [adapter contract](harness-adapters.md), [content model](normalized-content.md) and [OpenAPI schema](openapi.yaml).
