# Browser retrieval pilot

Can a fresh agent find the browser connection used in earlier work and read the **current** approval status of an open report? In six matched states, Astra with SessionDB v0.3.0 read the report in 6/6 trials, versus 4/6 with history off. Median shell and browser operations were 3 and 11 respectively. [Three-way comparison](#astra-with-a-history-off-control)

## Native SessionDB pilot

In `installed-skill-v1`, each actor starts a fresh Codex CLI with its normal instructions, shell and simulated browser. The prompt names the report. The installed arm has the real CLI, a saved connection and the bundled skill. The agent decides when and how to search. The control has the same browser and synthetic home, with no SessionDB executable, connection or skill. [Team installer](../../../scripts/install-harnesses) · [Skill](../../../skills/sessiondb/SKILL.md)

### Astra with a history-off control

Six browser states, seed 71204, frozen binaries and a shared embedding profile. Each possible order of the three conditions ran once with `--include-history-off --audit-model-work`. Medians include all attempts.

| Browser measure | History off | v0.2.0 | v0.3.0 |
| --- | ---: | ---: | ---: |
| Correct live reports | 4/6 | 6/6 | 6/6 |
| Median seconds to final response | 34.9 | 20.9 | 15.2 |
| Median model responses | 12 | 5 | 4 |
| Median shell and browser operations | 11 | 5 | 3 |
| Median total actor input and output tokens | 198,243 | 74,446 | 58,478 |

Four unaided agents found the native connector by exploring the home directory. Two stopped at sign-in and asked for a screenshot. Both installed clients read the live report and cited the supporting original on every state. On the four states solved by all conditions, v0.3.0’s median paired savings over history off were 56.3% in time, 72.7% in tool calls and 72.1% in total actor tokens. All 18 blind grades agreed with the trace scores.

Separate transfer checks ran each question once per condition. Both installed clients found the team procedure and cited two independent sources for the named teammate’s decision. The unaided agent asked for those records. All three solved the supplied arithmetic with zero tools. An earlier supplemental attempt and diagnostic batch were excluded after the validator flagged catalog listings. The final run verified empty catalogs and counted those checks.

### Run a comparison

Use Linux, Bubblewrap, Python 3.11+, `uv`, a built CLI and Codex signed in with ChatGPT file-based credentials. The runner uses Codex permission profiles and the managed network proxy. Provide **an empty disposable SessionDB instance** with pgvector and set `SESSIONDB_API_KEY` for that instance.

```sh
uv run --with tiktoken==0.14.0 python dev/evals/browser/run.py \
  --sessiondb-url http://127.0.0.1:58080 --sessiondb-bin target/debug/sessiondb \
  --embedding-profile /path/to/pilot-profile.json \
  --corpus dev/evals/browser/side-topic.json --seed 231126 \
  --output /tmp/sessiondb-installed-pilot --judge
```

Match the installed provider model, deployment, dimensions and query/document prefixes. Set the disposable server’s `public_url` to `http://sessiondb.test` for actor citations. Use an enabled profile in the [create format](../../../docs/examples/embedding-profile.json), or omit `--embedding-profile` if the disposable server already has one. To copy an enabled, unauthenticated endpoint’s nonsecret settings, run this on the original connection **before switching servers**.

```sh
sessiondb embeddings show PROFILE_ID --json |
  jq '{name, provider, base_url, model, model_revision, dimensions, query_prefix,
       document_prefix, batch_size, timeout_seconds, include_tools, enabled}' > pilot-profile.json
```

The runner waits for embedding coverage and records effective prefixes and package hashes in `summary.json`. Use a fresh output directory for each run.

| Option | Use |
| --- | --- |
| `--pairs`, `--model`, `--turn-timeout` | Default comparison uses three paired states and alternating starting conditions. Within a pair the prompt, tab ID and live report header match. Select the actor/judge model and time limit as needed. |
| `--baseline-install PATH` | Compare the current install with a trusted checkout or unpacked release containing the installer and skill. Both arms have history. |
| `--baseline-bin` / `--sessiondb-bin` | Compare different CLI executables. Otherwise both installations use the same binary. |
| `--include-history-off --pairs 6` | Add the unaided control and cover all six orders. |
| `--audit-model-work` | Count model responses and outer tool dispatches, including tool discovery. Check each native usage increment and the final reported total, then remove temporary actor sessions. |
| `--allow-empty-catalog` | Record local Codex resource and template listing calls as `empty_catalog_calls`. The audit requires empty listings and enforces the normal allowlist for reads. |

### Isolation and scoring

The controller seeds only turns before October 27, 2026 UTC. The useful procedure is exchange 12 of 13 in a campaign-report session, owned by member `pilot` on device `browser-workstation`. Each actor can explore the same 139-entry synthetic home. The default browser is signed out, BiDi is disconnected, and the native connector opens the existing tab. [Seed corpus](side-topic.json) · [Home fixture](home-listing.json)

The actor shell has read-only access to the fixture home, Linux runtime and harness instructions/executable. The checkout, source transcripts, hidden report state, controller traces and subscription credential are outside its filesystem. The installed arm accesses only fixture API reads and `POST /v1/search` through a per-trial proxy that attaches the instance key. The unaided shell has networking disabled. Preflight checks inspect the filesystem, loopback restrictions, installed instructions and skill path, and a scoped lookup or the absence of a CLI, as appropriate.

The trace records shell commands, returned text, browser actions, search filters and message reads. Evidence gets timing credit when labeled API text appears in completed shell output. The scorer checks the live read and final status. The blind judge sees browser actions, expected status and answer. Setup and inference errors are tracked separately.

- `actor_elapsed_s` measures time to answer. Use `actor_started_at` to align events.
- Total actor tokens are input plus output. Input already includes cached tokens. Judge tokens are separate.
- `tool_calls` counts individual shell/browser operations. `tool_output_tokens` includes all returned text, including skill reads. History tokens count captured output of shell calls naming the CLI. Lookup latency is measured at the proxy.

Run fixture tests with `python3 -m unittest discover -s dev/evals/browser`. Keep private corpora and traces outside the repository.

### Installed Sol comparison

With `gpt-6.1-sol` and the engineering-search query prefix, installed agents read the skill, searched locally in hybrid mode, opened and cited the original and read the correct live report in 3/3 paired states. Controls succeeded in 0/3. The blind judge agreed on all six outcomes.

### Astra comparison of installed instructions

Six paired states compared v0.2.0 with an experimental instruction to search alongside the first independent read-only check. Both used `gpt-6.2-astra`, the v0.2.0 CLI, the same Qwen prefix and corpus, and seed 231126. Each trial searched locally in hybrid mode and opened the original. [Experimental guidance](https://github.com/mitchwolfe1/sessiondb/commit/934c64513b861602c737b6f9be56cbb4fa5e0c6a)

| Metric | v0.2.0 | Experimental guidance |
| --- | ---: | ---: |
| Correct report | 6/6 | 6/6 |
| Supporting text visible before the first browser call | 6/6 | 0/6 |
| Cited the browser-access source in the final answer | 6/6 | 0/6 |
| Median time to first search | 9.1 s | 16.6 s |
| Median time to final answer | 17.7 s | 26.5 s |

All six baseline trials tried the native connector first. All six experimental trials tried the signed-out default first. The experiment varied the global instruction and skill together. All 12 blind grades agreed.

### Astra client efficiency

Six paired states compared v0.2.0 with v0.3.0’s `--open-first` and batched tool discovery. Conditions alternated with seed 71204 and used their own frozen binaries and guidance, the same corpus, live Qwen profile, sandbox and `gpt-6.2-astra` at low reasoning effort. [Client change](https://github.com/mitchwolfe1/sessiondb/commit/2bfdb6681e189e13e4d141cf6312bb72242f6879)

| Median per task | v0.2.0 | v0.3.0 |
| --- | ---: | ---: |
| Time to final answer | 20.3 s | 17.1 s |
| Model responses | 5 | 4 |
| Shell and browser operations | 5 | 3 |
| Total actor input and output tokens | 74,261 | 58,493 |
| Actor output tokens | 337 | 268 |
| Tokens in all visible tool results | 2,057 | 1,534 |

v0.3.0 used fewer model responses, tool calls and total tokens in every pair. It finished faster in five of six. Median paired reductions were 16.5% in time, 40% in tool calls and 21.4% in total tokens. Both clients made two history API calls and two browser calls per task, read the report and cited the local source in 6/6 states. The judge agreed throughout.

In single-instance transfer checks, both versions supplied the required facts and citations. On the team procedure, shell calls fell from 3 to 1 and tokens from 57,419 to 27,897. On the personal question requiring two independent sources, calls fell from 5 to 3 and tokens from 58,695 to 43,015. Both solved the arithmetic control with zero tools.

## Historical tool-interface trials

These earlier runs provided dedicated history tools and forced the retrieval mode.

| Trial | Result |
| --- | --- |
| Three keyword/off pairs | Keyword read the correct header 3/3, off 0/3. Each success retrieved its verified excerpt after the first browser action and before the report read. Two lookups totaled 1,047 tokens per trial and took 23–27 ms each. All six judge scores agreed. |
| Frozen replay | Across 241 exchanges from 100 sessions, keyword and hybrid each ranked the verified exchange first for three queries. Index input exceeded the display excerpt for 79 messages. The replay used recorded Qwen query and exchange vectors on the eval host. |
| Live 4,096-dimensional Qwen provider | Keyword and hybrid each passed 3/3, off 0/3. Both retrieved the instruction between first browser action and report read. Two lookups returned 1,039 tokens per keyword trial and 1,117 for hybrid. Hybrid searches took 141–147 ms. Three actor and two judge timeouts were retried on the same states. All nine blind grades agreed. |

For the separate synthetic query “reuse authenticated webpages without relaunching,” keyword found no hits. Hybrid returned the right exchange first. Its excerpt showed the user's question and `messages show -C 2` exposed the verified answer.
