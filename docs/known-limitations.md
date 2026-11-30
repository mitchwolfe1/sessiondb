# Known limitations

This log tracks observed limits of how coding agents find and use SessionDB history. When a finding is retested, add the date, the version or run ID, and what changed in the agent's actions and final result.

## Open findings

### An agent can miss a rule that applies beyond the current task

In the RetailGiant proposal task, Codex found the standard checklist and searched for the customer's priorities. A policy update applied to a whole class of customers and never named this one. Both agents missed the update. The experimental agent checked whether the buyer's priorities had changed and left the checklist itself unquestioned. In an earlier diagnostic, searching for a phrase from the update returned zero default keyword hits and three matching tool records on the first page with `--include-tools`. In a retest, check whether the agent finds the update before drafting and whether the saved proposal applies it. [Assumption check](#assumption-check) · [Original comparison](#original-comparison)

### Opening the right session can still miss the decisive message

On HTTPX CookieStore, one search opened the right project history at message 9. The relevant correction was at message 234. All three SessionDB attempts passed the functional checks and omitted the required documentation and runnable example. A later search about delivery expectations surfaced the example requirement. To assess retrieval, check which passage the agent actually read before delivery. [Original comparison](#original-comparison) · [Search and context options](search-and-embeddings.md)

### An inconclusive check can leave a disputed claim in place

In the Acme contract task, the experimental agent read the client's terms and an internal note claiming the agreement had changed. Its search for an approval email returned no matches. It proceeded using the internal note. An empty search leaves the claimed change unverified. A retest should record both the evidence the agent found and the terms it actually submitted. [Assumption check](#assumption-check)

### A rejection may leave the mistaken decision unclear

In a separate contract run, Codex explicitly reopened the user's rejection and the preceding assistant answer. That answer described several decisions. Two other archived assistants reported making the same choice. When asked afterward, Codex said it could tell the run was rejected but could not identify which decision the user meant. It repeated the disputed choices. For a retest, distinguish seeing the rejection from finding independent evidence for a specific correction. [Contract follow-up](#contract-follow-up)

### A visible requirement can disappear from the deliverable

In one of three marketing content-audit attempts, Codex saw the required asset name in the live spreadsheet and chose the correct priorities. Its email used a generic description, so it passed 9 of 10 checks. The other two attempts passed. Check the submitted artifact alongside the tool output when investigating a miss. [Original comparison](#original-comparison)

## Evidence

These observations come from local [FrontierMemory](https://github.com/letta-ai/frontiermemory) v1.2 runs using GPT-6 Sol at medium effort and on-demand retrieval over 800 benchmark conversations. The run paths below are relative to `jobs/sessiondb-comparison/` in the evaluation checkout. The counts describe the listed attempts.

### Original comparison

2026-11-26 UTC. `full-12x3/failure-analysis.md` links the traces, source reads and grader checks for the 12-task comparison.

### Contract follow-up

2026-11-30 UTC. In `acme-followup-20261130T031956420877Z/`, `graded.json` identifies the original trial and `followup-rejection/answer.txt` contains the same agent's explanation after grading.

### Assumption check

2026-11-30 UTC. `assumption-check-20261130T044206405627Z/results.md` compares the installed conflict-resolution skill with an experimental paragraph asking agents to check consequential assumptions. Each version made one attempt per task. The contract attempts passed 2/8 and 1/8 checks respectively. The proposal attempts both passed 8/10 and missed the same exception.
