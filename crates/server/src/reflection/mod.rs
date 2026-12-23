pub(crate) mod prompts;
pub(crate) mod provider;
pub(crate) mod transcript;
pub(crate) mod worker;

use anyhow::{Result, bail};
pub(crate) use provider::{ReflectionClient, credential};
use serde::Deserialize;
use sessiondb_types::{
    DocumentKind, ReflectionRun, ReflectionRunStatus, RevisionTrigger, is_valid_document_slug,
};
use sqlx::{PgPool, Postgres, Row, Transaction, postgres::PgRow};
use std::collections::{BTreeSet, HashSet};
use uuid::Uuid;
pub(crate) use worker::{execute_run, run};

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SurgicalEdit {
    pub old_text: String,
    pub new_text: String,
}

pub(crate) fn run_from_row(row: &PgRow) -> sqlx::Result<ReflectionRun> {
    let mode_str: String = row.try_get("mode")?;
    let status_str: String = row.try_get("status")?;
    Ok(ReflectionRun {
        id: row.try_get("id")?,
        model: row.try_get("model")?,
        mode: mode_str
            .parse()
            .unwrap_or(sessiondb_types::ReflectionMode::Fast),
        status: status_str.parse().unwrap_or(ReflectionRunStatus::Failed),
        sessions_processed: row.try_get::<i32, _>("sessions_processed")?.max(0) as u32,
        documents_created: row.try_get::<i32, _>("documents_created")?.max(0) as u32,
        documents_updated: row.try_get::<i32, _>("documents_updated")?.max(0) as u32,
        summary: row.try_get("summary")?,
        error: row.try_get("error")?,
        started_at: row.try_get("started_at")?,
        finished_at: row.try_get("finished_at")?,
    })
}

/// Extract unique valid `[[slug]]` wiki link targets from Markdown, skipping fenced code blocks.
pub(crate) fn parse_wiki_links(body_md: &str) -> Vec<String> {
    let mut found = BTreeSet::new();
    let mut in_fence = false;
    for line in body_md.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        while i + 4 <= bytes.len() {
            if bytes[i] == b'['
                && bytes[i + 1] == b'['
                && let Some(rel_end) = line[i + 2..].find("]]")
            {
                let raw = &line[i + 2..i + 2 + rel_end];
                // Support optional display alias syntax `[[slug|Label]]`
                let slug = raw.split('|').next().unwrap_or("").trim();
                if is_valid_document_slug(slug) {
                    found.insert(slug.to_owned());
                }
                i += 2 + rel_end + 2;
                continue;
            }
            i += 1;
        }
    }
    found.into_iter().collect()
}

/// Extract all UUIDs appearing after `/messages/` in Markdown text.
pub(crate) fn extract_message_citations(body_md: &str) -> Vec<Uuid> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let needle = "/messages/";
    let mut rest = body_md;
    while let Some(pos) = rest.find(needle) {
        let after = &rest[pos + needle.len()..];
        if after.len() >= 36
            && after.is_char_boundary(36)
            && let Ok(id) = Uuid::parse_str(&after[..36])
            && seen.insert(id)
        {
            found.push(id);
        }
        rest = after;
    }
    found
}

/// Normalize viewer or API message URLs to port-agnostic relative `/messages/<uuid>` paths.
pub(crate) fn normalize_message_urls(body_md: &str) -> String {
    let mut out = body_md.to_owned();
    for prefix in [
        "http://127.0.0.1:6768/messages/",
        "http://localhost:6768/messages/",
    ] {
        if out.contains(prefix) {
            out = out.replace(prefix, "/messages/");
        }
    }
    // Also normalize arbitrary `](http(s)://.../v1/messages/<uuid>` citations.
    let mut normalized = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(idx) = rest.find("](http") {
        let prefix = &rest[..idx + 2];
        let after = &rest[idx + 2..];
        let end = after.find(')').unwrap_or(after.len());
        let url = &after[..end];
        if let Some(pos) = url.find("/v1/messages/") {
            normalized.push_str(prefix);
            normalized.push_str("/messages/");
            normalized.push_str(&url[pos + "/v1/messages/".len()..]);
            rest = &after[end..];
        } else {
            normalized.push_str(prefix);
            normalized.push_str(url);
            rest = &after[end..];
        }
    }
    normalized.push_str(rest);
    normalized
}

/// Validate generated Markdown: strip minor leading preamble before `# `, reject leaked
/// tool-call markup, normalize message links to `/messages/<uuid>`, and scrub any
/// citations whose UUIDs do not correspond to real messages.
pub(crate) fn sanitize_generated_markdown(
    raw: &str,
    valid_message_ids: &HashSet<Uuid>,
) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("model returned empty document");
    }
    if trimmed.contains("<|open|>")
        || trimmed.contains("<|sep|>")
        || trimmed.contains("<|close|>")
        || trimmed.contains("<|call|>")
    {
        bail!("model output contained stray tool-call markup");
    }
    let body = if let Some(idx) = trimmed.find("# ") {
        if idx <= 400 {
            &trimmed[idx..]
        } else {
            bail!("model output did not start with a Markdown heading");
        }
    } else {
        bail!("model output missing top-level Markdown heading");
    };
    let mut normalized = normalize_message_urls(body);
    // Remove invalid message citations so hallucinated or session UUIDs never persist.
    for id in extract_message_citations(&normalized) {
        if !valid_message_ids.contains(&id) {
            let link_pat = format!("([msg](/messages/{id}))");
            normalized = normalized.replace(&link_pat, "");
            let bare_link = format!("[msg](/messages/{id})");
            normalized = normalized.replace(&bare_link, "");
            let raw_path = format!("/messages/{id}");
            normalized = normalized.replace(&raw_path, "");
        }
    }
    Ok(format!("{}\n", normalized.trim()))
}

/// Apply targeted exact-match replacements sequentially.
pub(crate) fn apply_surgical_edits(
    body_md: &str,
    edits: &[SurgicalEdit],
) -> (String, usize, usize) {
    let mut current = body_md.to_owned();
    let mut applied = 0;
    let mut missed = 0;
    for edit in edits {
        if !edit.old_text.is_empty() && current.contains(&edit.old_text) {
            current = current.replacen(&edit.old_text, &edit.new_text, 1);
            applied += 1;
        } else {
            missed += 1;
        }
    }
    (current, applied, missed)
}

/// Parse a JSON object from an LLM response, tolerating fenced code blocks and light wrappers.
pub(crate) fn extract_json_value(text: &str) -> Result<serde_json::Value> {
    let trimmed = text.trim();
    if trimmed.contains("<|open|>") || trimmed.contains("<|sep|>") {
        bail!("model output contained stray tool-call markup");
    }
    let stripped = if let Some(rest) = trimmed.strip_prefix("```") {
        let rest = rest
            .strip_prefix("json")
            .or_else(|| rest.strip_prefix("JSON"))
            .unwrap_or(rest);
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else {
        trimmed
    };
    if let Ok(val) = serde_json::from_str(stripped) {
        return Ok(val);
    }
    if let (Some(start), Some(end)) = (stripped.find('{'), stripped.rfind('}'))
        && end > start
        && let Ok(val) = serde_json::from_str(&stripped[start..=end])
    {
        return Ok(val);
    }
    bail!("model response did not contain valid JSON")
}

/// Synchronize `document_links` rows for `source_document_id` based on `[[slug]]` links in `body_md`.
pub(crate) async fn sync_document_links(
    tx: &mut Transaction<'_, Postgres>,
    source_document_id: Uuid,
    body_md: &str,
) -> sqlx::Result<()> {
    let targets = parse_wiki_links(body_md);
    sqlx::query("DELETE FROM document_links WHERE source_document_id = $1")
        .bind(source_document_id)
        .execute(&mut **tx)
        .await?;
    if !targets.is_empty() {
        sqlx::query(
            "INSERT INTO document_links (source_document_id, target_document_id)
             SELECT $1, d.id FROM documents d
             WHERE d.slug = ANY($2) AND d.id <> $1
             ON CONFLICT DO NOTHING",
        )
        .bind(source_document_id)
        .bind(&targets)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Refresh `document_links` across every document in the archive (useful after bootstrap/slow passes).
pub(crate) async fn resync_all_document_links(pool: &PgPool) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query("SELECT id, body_md FROM documents")
        .fetch_all(&mut *tx)
        .await?;
    for row in rows {
        let id: Uuid = row.try_get("id")?;
        let body: String = row.try_get("body_md")?;
        sync_document_links(&mut tx, id, &body).await?;
    }
    tx.commit().await
}

/// Upsert a topical document inside one transaction, recording an immutable revision,
/// session links, and outgoing wiki links. Returns `(document_id, created)`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn upsert_document_revision(
    pool: &PgPool,
    slug: &str,
    title: &str,
    scope: &str,
    kind: DocumentKind,
    body_md: &str,
    change_note: &str,
    trigger_kind: RevisionTrigger,
    session_ids: &[Uuid],
    replace_sessions: bool,
) -> Result<(Uuid, bool)> {
    if !is_valid_document_slug(slug) {
        bail!("invalid document slug: {slug}");
    }
    let mut tx = pool.begin().await?;
    let existing = sqlx::query("SELECT id, version FROM documents WHERE slug = $1 FOR UPDATE")
        .bind(slug)
        .fetch_optional(&mut *tx)
        .await?;

    let (doc_id, version, created) = if let Some(row) = existing {
        let id: Uuid = row.try_get("id")?;
        let prev_version: i32 = row.try_get("version")?;
        let next_version = prev_version + 1;
        sqlx::query(
            "UPDATE documents
             SET title = $2, scope = $3, kind = $4, body_md = $5, version = $6, updated_at = now()
             WHERE id = $1",
        )
        .bind(id)
        .bind(title)
        .bind(scope)
        .bind(kind.as_str())
        .bind(body_md)
        .bind(next_version)
        .execute(&mut *tx)
        .await?;
        (id, next_version, false)
    } else {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO documents (id, slug, title, scope, kind, body_md, version)
             VALUES ($1, $2, $3, $4, $5, $6, 1)",
        )
        .bind(id)
        .bind(slug)
        .bind(title)
        .bind(scope)
        .bind(kind.as_str())
        .bind(body_md)
        .execute(&mut *tx)
        .await?;
        (id, 1, true)
    };

    // Keep only session IDs that actually exist in `sessions` so FK checks never fail.
    let valid_sessions: Vec<Uuid> = if session_ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_scalar("SELECT id FROM sessions WHERE id = ANY($1)")
            .bind(session_ids)
            .fetch_all(&mut *tx)
            .await?
    };

    sqlx::query(
        "INSERT INTO document_revisions
            (id, document_id, version, title, scope, body_md, change_note, trigger_kind, source_session_ids)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::new_v4())
    .bind(doc_id)
    .bind(version)
    .bind(title)
    .bind(scope)
    .bind(body_md)
    .bind(change_note)
    .bind(trigger_kind.as_str())
    .bind(&valid_sessions)
    .execute(&mut *tx)
    .await?;

    if replace_sessions {
        sqlx::query("DELETE FROM document_sessions WHERE document_id = $1")
            .bind(doc_id)
            .execute(&mut *tx)
            .await?;
    }
    for sid in &valid_sessions {
        sqlx::query(
            "INSERT INTO document_sessions (document_id, session_id)
             VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(doc_id)
        .bind(sid)
        .execute(&mut *tx)
        .await?;
    }

    sync_document_links(&mut tx, doc_id, body_md).await?;
    tx.commit().await?;
    Ok((doc_id, created))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wiki_links_and_skips_code_fences() {
        let md = "\
# Topic
See [[review-queues]] and [[campaign-reporting|Campaign Reporting]].
Ignore [[Not Valid Slug]] and code fences:
```markdown
[[inside-code-fence]]
```
Also link [[browser-automation]] and [[review-queues]].
";
        assert_eq!(
            parse_wiki_links(md),
            vec![
                "browser-automation".to_owned(),
                "campaign-reporting".to_owned(),
                "review-queues".to_owned(),
            ]
        );
    }

    #[test]
    fn sanitizes_markdown_and_strips_invalid_message_uuids() {
        let valid = Uuid::new_v4();
        let invalid = Uuid::new_v4();
        let raw = format!(
            "Sure, here is the doc:\n\n# Demo\nValid ([msg](http://127.0.0.1:6768/messages/{valid})) and bad ([msg](/messages/{invalid}))."
        );
        let allowed = HashSet::from([valid]);
        let clean = sanitize_generated_markdown(&raw, &allowed).unwrap();
        assert!(clean.starts_with("# Demo\n"));
        assert!(clean.contains(&format!("([msg](/messages/{valid}))")));
        assert!(!clean.contains(&invalid.to_string()));
    }

    #[test]
    fn rejects_leaked_tool_call_markup() {
        let bad = "Plan<|open|>tools<|sep|>call Bash";
        assert!(sanitize_generated_markdown(bad, &HashSet::new()).is_err());
        assert!(extract_json_value(bad).is_err());
    }

    #[test]
    fn applies_surgical_edits_cleanly() {
        let doc = "# Demo\n\n- Old fact\n- Keep me\n";
        let (out, applied, missed) = apply_surgical_edits(
            doc,
            &[
                SurgicalEdit {
                    old_text: "- Old fact".into(),
                    new_text: "- Updated fact".into(),
                },
                SurgicalEdit {
                    old_text: "not present".into(),
                    new_text: "ignored".into(),
                },
            ],
        );
        assert_eq!(applied, 1);
        assert_eq!(missed, 1);
        assert_eq!(out, "# Demo\n\n- Updated fact\n- Keep me\n");
    }

    #[test]
    fn extracts_json_from_fenced_and_wrapped_outputs() {
        let fenced = "```json\n{\"skip\": false, \"title\": \"Hi\"}\n```";
        let v = extract_json_value(fenced).unwrap();
        assert_eq!(v["title"], "Hi");

        let wrapped = "Here is the JSON:\n{\"matched_slugs\": [\"a\"]}";
        let v2 = extract_json_value(wrapped).unwrap();
        assert_eq!(v2["matched_slugs"][0], "a");
    }
}
