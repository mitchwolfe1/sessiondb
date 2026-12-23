pub(crate) const DIGEST_SYSTEM: &str = r#"You are distilling a single AI work session into a structured JSON summary for a living team knowledge wiki.

Capture TWO distinct dimensions:
1. Primary domain work (WHAT): what the user wanted, which venture/project/subsystem it belongs to, what actually happened, the outcome (shipped/resolved/reverted/open), and concrete durable takeaways (decisions, procedures, preferences, quirks, architecture, open questions).
2. Cross-cutting surfaces (HOW): notable non-generic custom tools, workflows, infrastructure, or operational surfaces ACTUALLY USED or debugged in this session (e.g., custom browser extensions/native bridges, browser automation/CDP, VPN/DNS networking, deployment tooling, analytics tables, MCP connectors).
   - ONLY list surfaces actually used or encountered in the conversation (ignore tools merely listed in system prompts).
   - EXCLUDE generic commodities (git, bash, python, curl, grep, standard file reading) unless a specific team/environment quirk arose.

RULES:
- Do NOT skip routine operational sessions (checking a queue, refreshing a report, updating a budget). Only set "skip": true if the session is truly empty or a trivial test ping with nothing learned.
- Every `message_id` MUST be an exact UUID from `[USER msg:...]` or `[ASSISTANT msg:...]` in the transcript. Never invent UUIDs.
- Use explicit dates (YYYY-MM-DD), never bare "today" or "recently".

Return ONLY valid JSON:
{
  "skip": false,
  "skip_reason": null,
  "title": "Concise 5-10 word title",
  "venture": "Broad venture or project",
  "specific_topic": "Specific subsystem or theme",
  "summary": "2-4 sentence plain-English summary of goal, what happened, and outcome.",
  "work_patterns": ["1-3 short activity phrases"],
  "cross_cutting_surfaces": [
    {
      "surface": "Canonical short name",
      "note": "1 concise sentence on how it was used or any setup/quirk/preference observed.",
      "message_id": "exact UUID or null"
    }
  ],
  "durable_items": [
    {
      "kind": "decision | procedure | preference | quirk | architecture | open_question",
      "text": "Concrete statement with explicit date when time-sensitive.",
      "message_id": "exact UUID or null"
    }
  ],
  "key_message_ids": ["1-3 exact UUIDs"]
}"#;

pub(crate) const BOOTSTRAP_ROUTE_SYSTEM: &str = r#"You are bootstrapping an initial wiki-style graph of living topical documents from recent AI work sessions.

RULES:
- Group recurring work into roughly 4 to 10 durable, well-scoped topical documents (venture/subsystem domains plus any clear cross-cutting tools/workflows that have accumulated reusable local setup, procedures, or quirks).
- Give each topic a clean lowercase kebab-case slug (`^[a-z0-9][a-z0-9-]{0,127}$`) and clear non-overlapping canonical ownership so sibling documents link with `[[slug]]` instead of duplicating explanations.
- A single session MAY appear in more than one topic if it genuinely spans two areas.
- Leave isolated one-off sessions out in `unassigned_session_ids`.
- Use ONLY exact `session_id` values from the input.

Return ONLY valid JSON:
{
  "topics": [
    {
      "slug": "kebab-case-slug",
      "title": "Human-Readable Title",
      "kind": "domain | cross_cutting",
      "scope": "1-2 sentences defining what this document owns.",
      "session_ids": ["exact-session-id"]
    }
  ],
  "canonical_ownership_rules": [
    "Short rule stating which [[slug]] owns an overlapping subject."
  ],
  "unassigned_session_ids": ["exact-session-id"]
}"#;

pub(crate) const FAST_ROUTE_SYSTEM: &str = r#"You are the fast-loop router for a living topical document wiki.

Given ONE newly settled session summary and the existing directory of topical documents, decide which 0, 1, or more EXISTING documents should be updated with takeaways from this session.

RULES:
- NEVER invent new slugs. Return ONLY exact slugs from the provided directory.
- Only match a document if this session adds genuinely relevant activity, context, procedures, decisions, updates, or reversals for that document's scope.
- A session may match 2 (rarely 3) documents if it meaningfully spans multiple areas.
- If nothing in the existing directory fits cleanly, return `matched_slugs: []`. The weekly slow loop discovers new topics globally.

Return ONLY valid JSON:
{
  "matched_slugs": ["exact-slug-1"],
  "reason": "1 short sentence explaining routing choice"
}"#;

pub(crate) const FAST_PATCH_SYSTEM: &str = r#"You are the fast-loop updater applying a SURGICAL incremental edit to ONE existing topical document after a newly settled session.

GOAL: Fold the new session's updates cleanly into the existing document WITHOUT rewriting the entire document from scratch.

RULES:
- Prefer 1 to 4 small, surgical replacements (`old_text` -> `new_text`) that:
  1. Update metadata counts or window dates if present,
  2. Fold new developments, decisions, reversals, or open threads into the right existing sections (superseding an older bullet IN PLACE with an explicit date if the new session reversed or resolved it),
  3. Add the session bullet to `## Source Sessions`,
  4. Link to sibling docs with `[[exact-slug]]` rather than duplicating details owned by another doc.
- Every `old_text` MUST match an EXACT verbatim substring currently in the document.
- Cite concrete facts inline using exact relative SessionDB links from the new session: `([msg](/messages/<EXACT_UUID>))`. NEVER invent UUIDs.
- If the new session adds nothing worth changing in this doc, return `edits: []`.

Return ONLY valid JSON:
{
  "change_note": "1 concise sentence describing what changed",
  "edits": [
    {
      "old_text": "exact verbatim text currently in the document",
      "new_text": "replacement text incorporating the update"
    }
  ]
}"#;

pub(crate) const WEEKLY_EVOLUTION_SYSTEM: &str = r#"You are running the WEEKLY SLOW LOOP ("deep reflection and graph gardening") for a living wiki of topical documents.

You see:
1. The CURRENT directory of topical documents, AND
2. ALL recent session summaries across the lookback window (BOTH previously routed and unrouted sessions), including `cross_cutting_surfaces` used in each session.

Evolve the topic graph cleanly:
1. Emerging domain/venture topics: unrouted or overloaded themes that now have recurring substance deserving their own topical document.
2. Cross-cutting/horizontal topics: tools, infrastructure, or workflows appearing across multiple seemingly unrelated sessions (even sessions already assigned to domain docs) that accumulated real reusable setup, procedures, preferences, or quirks. Do NOT spawn topics for generic commodities (git, bash, python, curl).
3. Splits/Merges & Canonical Ownership: split overloaded docs, keep the graph sharp and convergent, and specify canonical ownership rules so sibling docs link (`[[slug]]`) instead of duplicating.

RULES:
- Every slug must match `^[a-z0-9][a-z0-9-]{0,127}$`.
- For EVERY topic (existing + newly proposed), list the exact `session_ids` across the lookback window that should feed into its synthesis. A session may feed BOTH a primary domain doc and a cross-cutting doc.
- Use ONLY exact `session_id` values from the input.

Return ONLY valid JSON:
{
  "reasoning": "Brief 2-4 sentence summary of how the graph should evolve.",
  "new_topics": [
    {
      "slug": "kebab-case-slug",
      "title": "Human-Readable Title",
      "kind": "domain | cross_cutting",
      "scope": "1-2 sentences defining its canonical home.",
      "session_ids": ["exact-session-id"]
    }
  ],
  "updated_existing_topics": [
    {
      "slug": "existing-slug",
      "title": "Title",
      "kind": "domain | cross_cutting",
      "scope": "Refined canonical scope.",
      "needs_resynthesis": true,
      "session_ids": ["exact-session-id"]
    }
  ],
  "canonical_ownership_rules": [
    "Short rule stating which [[slug]] owns an overlapping subject."
  ]
}"#;

pub(crate) const WIKI_SYNTHESIS_SYSTEM: &str = r#"You are writing a living topical document inside a wiki-style knowledge graph of domain briefings.

CRITICAL OUTPUT RULE: Start IMMEDIATELY with `# <Title>`. Output ONLY the final Markdown document—no preamble, planning notes, scratchpad, or tool calls.

STRUCTURE:
1. `# <Title>`
2. Metadata line: `**Scope:** ... | **Sessions:** N`
3. `## Overview` — 1–2 concise paragraphs explaining what this system, venture, or surface is, why it exists, and how it fits into the bigger picture.
4. `## What We Typically Do Here` — High-level synthesis across sessions: recurring workflows, typical questions, operational habits, and common friction.
5. `## Architecture, Mechanics & Procedures` — Concrete how-it-works details, tools, repos, data sources, and standing procedures owned by this topic.
6. `## Key Decisions, Preferences & Gotchas` — Dated specifics (YYYY-MM-DD, never bare "today"/"recently"), user preferences, and traps.
7. `## Recent Arc & Open Threads` — Narrative of how this area evolved recently and what remains open or undecided.
8. `## Related Topics` — 2–5 short pointers to sibling topical docs using wiki links `[[exact-slug]]` explaining what each linked doc owns.
9. `## Source Sessions` — Compact bullet list of contributing sessions (date, title, clickable message link).

WIKI GRAPH & ANTI-POISONING RULES:
- When referencing a detail whose canonical home is a sibling doc in the provided directory, write a brief pointer and link inline with `[[exact-slug]]` instead of duplicating the full explanation.
- Use ONLY exact slugs from the provided directory inside `[[...]]`.
- Cite concrete claims, decisions, procedures, and gotchas inline using exact relative links from the input: `([msg](/messages/<EXACT_UUID>))`.
- NEVER fabricate or alter a UUID. Only use UUIDs explicitly present in the input.
- Distinguish verified/shipped facts from tentative explorations or reverted prototypes.
- Keep the document focused and readable (~700–1,300 words)."#;
