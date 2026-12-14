# Search and embeddings

Search returns excerpts from original messages across the team. Keyword search works on PostgreSQL. An enabled embedding profile adds semantic and hybrid search.

## Keyword search

```sh
sessiondb search --open-first -- "webhook retry"
sessiondb search --mode keyword --sort newest -- '"payment failed"'
```

Plain keywords favor exchanges that cover more distinct terms, then use length-normalized PostgreSQL cover density. Use `AND`, `OR`, quoted phrases or `-word` for web-search syntax. Each alternative needs a positive term.

An exchange includes a user request and its replies on one branch. Standalone messages are indexed separately. Large exchanges split at block and word boundaries, with a size limit for unbroken strings. The index covers text, JSON and artifact descriptions. Add `--include-tools`, `--role tool` or `--tool-name NAME` for tool calls and results. Reasoning blocks and binary data are excluded.

A page defaults to three original messages. Each hit carries an excerpt of up to 480 characters, the message URL, block index, branch, timestamp and collecting source. `--open-first` opens the first original. Another hit’s `show_command` opens it on its own branch. Use the cursor for more results. [CLI context options](cli.md#everyday-use)

For `--open-first`, the CLI checks for an immediate, unambiguous recorded user reply after the selected exchange’s final assistant message. If the reply is outside the ordinary context window, the CLI uses one additional branch-context read at the exchange endpoint. It looks for a direct reaction or a correction referring to the preceding work, using conservative English wording cues. A reply from a different branch, an injected instruction, a new topic or unclear wording leaves the outcome unknown.

The text output links the later reply. JSON includes `first_followup.status` as `later_user_reply`, `unknown` or `unavailable` for a failed optional read. A linked reply carries its message ID, original URL, a verbatim excerpt of up to 400 characters, and a truncation flag. It is evidence to interpret in context. Success and failure judgments remain with the reader.

## Searching prior work

Search across the team for shared procedures. Use `--member HANDLE` or `--mine` for a person's work and `--local` for the current member and device. `--device LABEL` selects an exact device. Member, device, project, harness, tag, tool, role, origin and time filters apply before scoring and coverage.

With `searchThreadContext` support, the CLI identifies the active thread from exactly one of `CODEX_THREAD_ID`, `PI_SESSION_ID`, `CLAUDE_CODE_SESSION_ID` or `ANTIGRAVITY_CONVERSATION_ID`. The server skips that native ID within its harness, using known member and device labels to narrow the exclusion across source bindings. A plain terminal or ambiguous caller searches the requested scope. Use `--include-current` to include the active thread.

Relevance ranks ordinary work ahead of harness-injected text. Mixed exchanges score these origins separately. `--origin harness` finds instructions directly. Newest-first keyword search keeps chronological order. [Search context contract](api.md#search)

## Retrieval modes

| Mode | Ranking |
| --- | --- |
| `keyword` | English full-text terms. Accepts relevance or newest-first ordering. |
| `semantic` | Exact pgvector cosine distance to the embedded query. |
| `hybrid` | Reciprocal rank fusion of up to 200 keyword and 200 semantic candidates, using `1 / (60 + rank)` per list. |

For an intact exchange the server uses its whole-text vector. If a filter or origin split selects only part, it compares eligible member passages. The result cites one original message and identifies which retrievers found it. Freshly synced text can rank by keyword while embeddings catch up. Cursors bind the query, filters, ordering, active-thread context and profile.

## Configure semantic and hybrid search

1. Install pgvector for the server's PostgreSQL version. Run `CREATE EXTENSION vector` in the SessionDB database, then `sessiondb-server migrate`. Rerunning migration provisions the cache on an existing catalog.
2. Copy the [embedding profile example](examples/embedding-profile.json) to `profile.json`. Set the OpenAI-compatible provider URL, immutable model deployment and revision, dimensions, prefixes, batch size, timeout and tool policy.
3. For an authenticated provider, set `SESSIONDB_EMBEDDING_API_KEY` and `SESSIONDB_EMBEDDING_BASE_URL` on the server and use `env:SESSIONDB_EMBEDDING_API_KEY` as the profile’s `credential_ref`. Omit the reference for an unauthenticated endpoint. The server sends the key only to the exact configured base URL and disables redirects.
4. Create the profile and enable it. Disable any active profile before switching.

```sh
sessiondb embeddings create profile.json
sessiondb embeddings enable PROFILE_ID
sessiondb embeddings show PROFILE_ID --json
sessiondb search --mode hybrid --open-first -- "reuse an authenticated browser session"
```

A profile fixes the model, declared revision, dimensions, prefixes, chunking version 1 and L2 normalization. Only `enabled` can change. Use a new profile and cache when replacing the model or transforms. A missing enabled profile returns `409 embedding_not_configured`. A failed query embedding returns `503 embedding_provider_unavailable`. Keyword search remains available.

## Indexing and coverage

Enabling a profile queues existing exchange segments and member passages. Each accepted file queues new text hashes in the same transaction as its messages and keyword index. PostgreSQL holds pending inputs, expiring claims, retry times and finished vectors. Identical text reuses a vector within its profile. The indexer releases claims on shutdown, retries failed batches individually with backoff and reclaims unreferenced vectors.

Provider calls run outside the transaction. The server sends `model`, an `input` array and `encoding_format: "float"` to `BASE_URL/embeddings`. It validates the returned model, sample indexes, dimensions and finite, nonzero vector norms. Inputs include the configured prefix and use chunks of up to 7,900 bytes. Chunk vectors are normalized, weighted by text bytes, combined and normalized again.

Keyword coverage counts distinct eligible messages. Vector coverage reports eligible segments and those with usable vectors. Profile detail shows ready, pending and retrying inputs. Migrations 0004–0006 backfill previously accepted records. [Migration guide](operations.md#migrations-and-upgrades) · [Browser eval](../dev/evals/browser/README.md#native-sessiondb-pilot)
