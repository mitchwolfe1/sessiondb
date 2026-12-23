use super::{
    SurgicalEdit, apply_surgical_edits, prompts, resync_all_document_links, run_from_row,
    sanitize_generated_markdown, transcript, upsert_document_revision,
};
use crate::{AppState, config::ReflectionConfig};
use anyhow::{Result, anyhow, bail};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::Deserialize;
use serde_json::Value;
use sessiondb_types::{
    CrossCuttingSurface, DocumentKind, DurableItem, ReflectionMode, ReflectionRun,
    ReflectionRunRequest, RevisionTrigger, SessionSummary, is_valid_document_slug,
};
use sqlx::{PgPool, Row};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use tokio::{
    sync::{Semaphore, watch},
    task::{JoinHandle, JoinSet},
};
use uuid::Uuid;

struct RunGuard(Arc<std::sync::atomic::AtomicBool>);
impl Drop for RunGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone)]
struct DocHeader {
    slug: String,
    title: String,
    scope: String,
    kind: DocumentKind,
    body_md: String,
    version: u32,
    session_count: usize,
}

#[derive(Deserialize)]
struct DigestPayload {
    #[serde(default)]
    skip: bool,
    #[serde(default)]
    skip_reason: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    venture: Option<String>,
    #[serde(default)]
    specific_topic: Option<String>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    work_patterns: Vec<String>,
    #[serde(default)]
    cross_cutting_surfaces: Vec<RawSurface>,
    #[serde(default)]
    durable_items: Vec<RawDurableItem>,
    #[serde(default)]
    key_message_ids: Vec<String>,
}

#[derive(Deserialize)]
struct RawSurface {
    #[serde(default)]
    surface: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    message_id: Option<String>,
}

#[derive(Deserialize)]
struct RawDurableItem {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    message_id: Option<String>,
}

#[derive(Deserialize)]
struct BootstrapPlan {
    #[serde(default)]
    topics: Vec<PlannedTopic>,
    #[serde(default)]
    canonical_ownership_rules: Vec<String>,
}

#[derive(Deserialize)]
struct PlannedTopic {
    slug: String,
    title: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    session_ids: Vec<String>,
    #[serde(default = "default_true")]
    needs_resynthesis: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
struct FastRouteResult {
    #[serde(default)]
    matched_slugs: Vec<String>,
}

#[derive(Deserialize)]
struct FastPatchResult {
    #[serde(default)]
    change_note: String,
    #[serde(default)]
    edits: Vec<SurgicalEdit>,
}

#[derive(Deserialize)]
struct WeeklyPlan {
    #[serde(default)]
    reasoning: String,
    #[serde(default)]
    new_topics: Vec<PlannedTopic>,
    #[serde(default)]
    updated_existing_topics: Vec<PlannedTopic>,
    #[serde(default)]
    canonical_ownership_rules: Vec<String>,
}

fn parse_kind(raw: &str) -> DocumentKind {
    match raw.trim() {
        "cross_cutting" => DocumentKind::CrossCutting,
        "manual" => DocumentKind::Manual,
        _ => DocumentKind::Domain,
    }
}

/// Acquire run guard, insert the `reflection_runs` row, and spawn the work in a detached task
/// so client disconnects cannot cancel an in-flight run or leave its row stuck in `running`.
pub(crate) async fn start_run(
    state: Arc<AppState>,
    config: ReflectionConfig,
    request: ReflectionRunRequest,
) -> Result<(ReflectionRun, JoinHandle<Result<ReflectionRun>>)> {
    if state
        .reflection_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        bail!("reflection_run_in_progress");
    }
    let guard = RunGuard(state.reflection_running.clone());

    let run_id = Uuid::new_v4();
    let initial_row = sqlx::query(
        "INSERT INTO reflection_runs (id, model, mode, status) VALUES ($1, $2, $3, 'running')
         RETURNING *",
    )
    .bind(run_id)
    .bind(&config.model)
    .bind(request.mode.as_str())
    .fetch_one(&state.pool)
    .await?;
    let initial_run = run_from_row(&initial_row)?;

    let handle = tokio::spawn(async move {
        let _guard = guard;
        let outcome = match request.mode {
            ReflectionMode::Bootstrap => run_bootstrap(&state, &config, &request, run_id).await,
            ReflectionMode::Fast => run_fast(&state, &config, &request, run_id).await,
            ReflectionMode::Slow => run_slow(&state, &config, &request, run_id).await,
        };

        match outcome {
            Ok((sessions_processed, documents_created, documents_updated, summary)) => {
                let row = sqlx::query(
                    "UPDATE reflection_runs
                     SET status = 'completed', sessions_processed = $2, documents_created = $3,
                         documents_updated = $4, summary = $5, finished_at = now()
                     WHERE id = $1 RETURNING *",
                )
                .bind(run_id)
                .bind(sessions_processed as i32)
                .bind(documents_created as i32)
                .bind(documents_updated as i32)
                .bind(summary)
                .fetch_one(&state.pool)
                .await?;
                Ok(run_from_row(&row)?)
            }
            Err(error) => {
                let err_text = format!("{error:#}");
                let row = sqlx::query(
                    "UPDATE reflection_runs
                     SET status = 'failed', error = $2, finished_at = now()
                     WHERE id = $1 RETURNING *",
                )
                .bind(run_id)
                .bind(&err_text)
                .fetch_one(&state.pool)
                .await?;
                tracing::warn!(%run_id, mode = %request.mode, error = %err_text, "reflection run failed");
                Ok(run_from_row(&row)?)
            }
        }
    });

    Ok((initial_run, handle))
}

/// Acquire run guard and execute one reflection cycle to completion.
pub(crate) async fn execute_run(
    state: Arc<AppState>,
    config: ReflectionConfig,
    request: ReflectionRunRequest,
) -> Result<ReflectionRun> {
    let (_, handle) = start_run(state, config, request).await?;
    handle
        .await
        .map_err(|err| anyhow!("reflection task panicked: {err}"))?
}

fn resolve_window(
    profile: &ReflectionConfig,
    request: &ReflectionRunRequest,
) -> (DateTime<Utc>, DateTime<Utc>) {
    let now = Utc::now();
    let lookback = request.lookback_days.unwrap_or(profile.lookback_days);
    let idle = request.idle_minutes.unwrap_or(profile.idle_minutes);
    let since = now - ChronoDuration::days(i64::from(lookback));
    let settled = now - ChronoDuration::minutes(i64::from(idle));
    let until = match request.until_days.filter(|&d| d > 0) {
        Some(d) => (now - ChronoDuration::days(i64::from(d))).min(settled),
        None => settled,
    };
    (since, until)
}

/// Digest all settled sessions in the time window that are missing or behind their latest message sequence.
async fn digest_pending_sessions(
    state: &Arc<AppState>,
    profile: &ReflectionConfig,
    since: DateTime<Utc>,
    settled_before: DateTime<Utc>,
    max_sessions: i64,
    run_id: Uuid,
) -> Result<Vec<SessionSummary>> {
    let candidates = sqlx::query(
        "SELECT s.id, s.title, s.harness, s.recorded_cwd, s.updated_at, s.relations,
                src.member, src.device_label,
                COALESCE(MAX(m.sequence), 0) AS max_seq
         FROM sessions s
         LEFT JOIN sources src ON src.id = s.source_id
         LEFT JOIN messages m ON m.session_id = s.id
         LEFT JOIN session_summaries ss ON ss.session_id = s.id
         WHERE s.updated_at >= $1
           AND s.updated_at <= $2
         GROUP BY s.id, src.member, src.device_label, ss.session_id, ss.last_message_seq
         HAVING COALESCE(MAX(m.sequence), 0) > 0
            AND (ss.session_id IS NULL OR COALESCE(MAX(m.sequence), 0) > ss.last_message_seq)
         ORDER BY s.updated_at ASC
         LIMIT $3",
    )
    .bind(since)
    .bind(settled_before)
    .bind(max_sessions)
    .fetch_all(&state.pool)
    .await?;

    struct PendingDigest {
        session_id: Uuid,
        native_title: String,
        updated_at: DateTime<Utc>,
        max_seq: i64,
        valid_message_ids: HashSet<Uuid>,
        user_prompt: String,
    }

    let mut queue = Vec::new();
    for row in candidates {
        let session_id: Uuid = row.try_get("id")?;
        let native_title: String = row.try_get("title")?;
        let harness: String = row.try_get("harness")?;
        let cwd: Option<String> = row.try_get("recorded_cwd")?;
        let updated_at: DateTime<Utc> = row.try_get("updated_at")?;
        let relations: Value = row.try_get("relations")?;
        let member: Option<String> = row.try_get("member")?;
        let device: Option<String> = row.try_get("device_label")?;
        let max_seq: i64 = row.try_get("max_seq")?;

        if transcript::is_subagent_session(&relations) {
            upsert_skipped_summary(
                &state.pool,
                session_id,
                &profile.model,
                max_seq,
                &native_title,
                "subagent_session",
                updated_at,
            )
            .await?;
            continue;
        }

        let msg_rows = sqlx::query(
            "SELECT id, sequence, role, origin, content
             FROM messages WHERE session_id = $1 ORDER BY sequence ASC",
        )
        .bind(session_id)
        .fetch_all(&state.pool)
        .await?;

        let raw_msgs: Vec<transcript::RawMessageRow> = msg_rows
            .into_iter()
            .map(|r| {
                Ok(transcript::RawMessageRow {
                    id: r.try_get("id")?,
                    sequence: r.try_get("sequence")?,
                    role: r.try_get("role")?,
                    origin: r.try_get("origin")?,
                    content: r.try_get("content")?,
                })
            })
            .collect::<sqlx::Result<Vec<_>>>()?;

        let formatted = transcript::format_transcript(&raw_msgs);
        if formatted.user_turns == 0 || formatted.text.trim().len() < 40 {
            upsert_skipped_summary(
                &state.pool,
                session_id,
                &profile.model,
                formatted.max_sequence.max(max_seq),
                &native_title,
                "no_user_turns",
                updated_at,
            )
            .await?;
            continue;
        }

        let date_str = updated_at.format("%Y-%m-%d").to_string();
        let user_prompt = format!(
            "Session ID: {session_id}\nDate: {date_str}\nMember: {} | Device: {} | Harness: {harness}\nRecorded CWD: {}\nNative Title: {native_title}\n\n--- TRANSCRIPT ---\n{}",
            member.as_deref().unwrap_or("unattributed"),
            device.as_deref().unwrap_or("unknown"),
            cwd.as_deref().unwrap_or("unknown"),
            formatted.text
        );
        queue.push(PendingDigest {
            session_id,
            native_title,
            updated_at,
            max_seq: formatted.max_sequence.max(max_seq),
            valid_message_ids: formatted.valid_message_ids,
            user_prompt,
        });
    }

    let semaphore = Arc::new(Semaphore::new(6));
    let mut join_set: JoinSet<Result<Option<SessionSummary>>> = JoinSet::new();
    for item in queue {
        let permit = semaphore.clone().acquire_owned().await?;
        let state_c = Arc::clone(state);
        let profile_c = profile.clone();
        join_set.spawn(async move {
            let _permit = permit;
            let json_val = match state_c
                .reflection_client
                .chat_json(
                    &profile_c,
                    prompts::DIGEST_SYSTEM,
                    &item.user_prompt,
                    2048,
                    Some(0.15),
                )
                .await
            {
                Ok(val) => val,
                Err(err) => {
                    tracing::warn!(session_id = %item.session_id, %err, "failed to digest session; skipping for retry");
                    return Ok(None);
                }
            };
            let payload: DigestPayload = match serde_json::from_value(json_val) {
                Ok(p) => p,
                Err(err) => {
                    tracing::warn!(session_id = %item.session_id, %err, "invalid digest payload; skipping for retry");
                    return Ok(None);
                }
            };

            let surfaces: Vec<CrossCuttingSurface> = payload
                .cross_cutting_surfaces
                .into_iter()
                .filter(|s| !s.surface.trim().is_empty())
                .map(|s| CrossCuttingSurface {
                    surface: s.surface,
                    note: s.note,
                    message_id: s
                        .message_id
                        .as_deref()
                        .and_then(|v| Uuid::parse_str(v).ok())
                        .filter(|id| item.valid_message_ids.contains(id)),
                })
                .collect();

            let items: Vec<DurableItem> = payload
                .durable_items
                .into_iter()
                .filter(|i| !i.text.trim().is_empty())
                .map(|i| DurableItem {
                    kind: if i.kind.is_empty() {
                        "note".into()
                    } else {
                        i.kind
                    },
                    text: i.text,
                    message_id: i
                        .message_id
                        .as_deref()
                        .and_then(|v| Uuid::parse_str(v).ok())
                        .filter(|id| item.valid_message_ids.contains(id)),
                })
                .collect();

            let mut keys: Vec<Uuid> = payload
                .key_message_ids
                .into_iter()
                .filter_map(|v| Uuid::parse_str(&v).ok())
                .filter(|id| item.valid_message_ids.contains(id))
                .collect();
            if keys.is_empty()
                && let Some(first) = item.valid_message_ids.iter().next().copied()
            {
                keys.push(first);
            }

            let title = if payload.title.trim().is_empty() {
                item.native_title.clone()
            } else {
                payload.title.trim().to_owned()
            };
            let summary_row = sqlx::query(
                "INSERT INTO session_summaries
                    (session_id, model, last_message_seq, skipped, skip_reason, title, venture,
                     specific_topic, summary, work_patterns, cross_cutting_surfaces, durable_items,
                     key_message_ids, source_updated_at, updated_at)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,now())
                 ON CONFLICT (session_id) DO UPDATE SET
                    model = EXCLUDED.model,
                    last_message_seq = EXCLUDED.last_message_seq,
                    skipped = EXCLUDED.skipped,
                    skip_reason = EXCLUDED.skip_reason,
                    title = EXCLUDED.title,
                    venture = EXCLUDED.venture,
                    specific_topic = EXCLUDED.specific_topic,
                    summary = EXCLUDED.summary,
                    work_patterns = EXCLUDED.work_patterns,
                    cross_cutting_surfaces = EXCLUDED.cross_cutting_surfaces,
                    durable_items = EXCLUDED.durable_items,
                    key_message_ids = EXCLUDED.key_message_ids,
                    source_updated_at = EXCLUDED.source_updated_at,
                    updated_at = now()
                 RETURNING *",
            )
            .bind(item.session_id)
            .bind(&profile_c.model)
            .bind(item.max_seq)
            .bind(payload.skip)
            .bind(payload.skip_reason)
            .bind(&title)
            .bind(payload.venture)
            .bind(payload.specific_topic)
            .bind(payload.summary)
            .bind(&payload.work_patterns)
            .bind(serde_json::to_value(&surfaces)?)
            .bind(serde_json::to_value(&items)?)
            .bind(&keys)
            .bind(item.updated_at)
            .fetch_one(&state_c.pool)
            .await?;

            let _ = sqlx::query(
                "UPDATE reflection_runs SET sessions_processed = sessions_processed + 1 WHERE id = $1",
            )
            .bind(run_id)
            .execute(&state_c.pool)
            .await;

            let summary = summary_from_row(&summary_row)?;
            if summary.skipped {
                Ok(None)
            } else {
                Ok(Some(summary))
            }
        });
    }

    let mut digested = Vec::new();
    while let Some(res) = join_set.join_next().await {
        match res {
            Ok(Ok(Some(summary))) => digested.push(summary),
            Ok(Ok(None)) => {}
            Ok(Err(err)) => return Err(err),
            Err(join_err) => return Err(anyhow!("digest worker panicked: {join_err}")),
        }
    }
    digested.sort_by_key(|s| s.source_updated_at);
    Ok(digested)
}

async fn upsert_skipped_summary(
    pool: &PgPool,
    session_id: Uuid,
    model: &str,
    last_seq: i64,
    title: &str,
    reason: &str,
    source_updated_at: DateTime<Utc>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO session_summaries
            (session_id, model, last_message_seq, skipped, skip_reason, title, summary, source_updated_at, updated_at)
         VALUES ($1,$2,$3,true,$4,$5,'',$6,now())
         ON CONFLICT (session_id) DO UPDATE SET
            model = EXCLUDED.model,
            last_message_seq = EXCLUDED.last_message_seq,
            skipped = true,
            skip_reason = EXCLUDED.skip_reason,
            source_updated_at = EXCLUDED.source_updated_at,
            updated_at = now()",
    )
    .bind(session_id)
    .bind(model)
    .bind(last_seq)
    .bind(reason)
    .bind(title)
    .bind(source_updated_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub(crate) fn summary_from_row(row: &sqlx::postgres::PgRow) -> sqlx::Result<SessionSummary> {
    let surfaces_val: Value = row.try_get("cross_cutting_surfaces")?;
    let items_val: Value = row.try_get("durable_items")?;
    Ok(SessionSummary {
        session_id: row.try_get("session_id")?,
        model: row.try_get("model")?,
        last_message_seq: row.try_get::<i64, _>("last_message_seq")?.max(0) as u64,
        skipped: row.try_get("skipped")?,
        skip_reason: row.try_get("skip_reason")?,
        title: row.try_get("title")?,
        venture: row.try_get("venture")?,
        specific_topic: row.try_get("specific_topic")?,
        summary: row.try_get("summary")?,
        work_patterns: row.try_get("work_patterns")?,
        cross_cutting_surfaces: serde_json::from_value(surfaces_val).unwrap_or_default(),
        durable_items: serde_json::from_value(items_val).unwrap_or_default(),
        key_message_ids: row.try_get("key_message_ids")?,
        source_updated_at: row.try_get("source_updated_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

async fn load_recent_summaries(
    pool: &PgPool,
    since: DateTime<Utc>,
    until: DateTime<Utc>,
) -> sqlx::Result<Vec<SessionSummary>> {
    let rows = sqlx::query(
        "SELECT * FROM session_summaries
         WHERE NOT skipped AND source_updated_at >= $1 AND source_updated_at <= $2
         ORDER BY source_updated_at ASC",
    )
    .bind(since)
    .bind(until)
    .fetch_all(pool)
    .await?;
    rows.iter().map(summary_from_row).collect()
}

async fn load_all_docs(pool: &PgPool) -> sqlx::Result<Vec<DocHeader>> {
    let rows = sqlx::query(
        "SELECT d.slug, d.title, d.scope, d.kind, d.body_md, d.version,
                COUNT(ds.session_id) AS session_count
         FROM documents d
         LEFT JOIN document_sessions ds ON ds.document_id = d.id
         GROUP BY d.id
         ORDER BY d.slug ASC",
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|r| {
            let kind_str: String = r.try_get("kind")?;
            Ok(DocHeader {
                slug: r.try_get("slug")?,
                title: r.try_get("title")?,
                scope: r.try_get("scope")?,
                kind: parse_kind(&kind_str),
                body_md: r.try_get("body_md")?,
                version: r.try_get::<i32, _>("version")?.max(1) as u32,
                session_count: r.try_get::<i64, _>("session_count")?.max(0) as usize,
            })
        })
        .collect()
}

async fn load_message_excerpts(pool: &PgPool, ids: &[Uuid]) -> sqlx::Result<HashMap<Uuid, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query("SELECT id, content FROM messages WHERE id = ANY($1)")
        .bind(ids)
        .fetch_all(pool)
        .await?;
    let mut map = HashMap::with_capacity(rows.len());
    for row in rows {
        let id: Uuid = row.try_get("id")?;
        let content: Value = row.try_get("content")?;
        map.insert(id, transcript::message_excerpt(&content, 240));
    }
    Ok(map)
}

fn collect_summary_message_ids(summaries: &[&SessionSummary]) -> Vec<Uuid> {
    let mut ids = HashSet::new();
    for s in summaries {
        for id in &s.key_message_ids {
            ids.insert(*id);
        }
        for item in &s.durable_items {
            if let Some(id) = item.message_id {
                ids.insert(id);
            }
        }
        for cc in &s.cross_cutting_surfaces {
            if let Some(id) = cc.message_id {
                ids.insert(id);
            }
        }
    }
    ids.into_iter().collect()
}

fn format_summary_for_synthesis(s: &SessionSummary, excerpts: &HashMap<Uuid, String>) -> String {
    let date = s.source_updated_at.format("%Y-%m-%d");
    let keys: Vec<String> = s
        .key_message_ids
        .iter()
        .filter(|id| excerpts.contains_key(id))
        .map(|id| format!("/messages/{id}"))
        .collect();
    let mut out = format!(
        "### [{date}] {} (session_id={})\nSummary: {}\nWork patterns: {}\nKey messages: {}",
        s.title,
        s.session_id,
        s.summary,
        s.work_patterns.join(", "),
        keys.join(", ")
    );
    if !s.cross_cutting_surfaces.is_empty() {
        out.push_str("\nCross-cutting surfaces used:");
        for c in &s.cross_cutting_surfaces {
            if let Some(id) = c.message_id.filter(|id| excerpts.contains_key(id)) {
                out.push_str(&format!(
                    "\n  * [{}] {} (/messages/{id})",
                    c.surface, c.note
                ));
            } else {
                out.push_str(&format!("\n  * [{}] {}", c.surface, c.note));
            }
        }
    }
    if !s.durable_items.is_empty() {
        out.push_str("\nDurable items:");
        for item in &s.durable_items {
            if let Some(id) = item.message_id.filter(|id| excerpts.contains_key(id)) {
                let ex = excerpts.get(&id).map(String::as_str).unwrap_or("");
                out.push_str(&format!(
                    "\n  * [{}] {} (/messages/{id} | excerpt: \"{ex}\")",
                    item.kind, item.text
                ));
            } else {
                out.push_str(&format!("\n  * [{}] {}", item.kind, item.text));
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
async fn synthesize_and_save_topic(
    state: &AppState,
    profile: &ReflectionConfig,
    slug: &str,
    title: &str,
    scope: &str,
    kind: DocumentKind,
    sessions: &[&SessionSummary],
    directory: &[(String, String, String)],
    ownership_rules: &[String],
    existing_md: Option<&str>,
    trigger: RevisionTrigger,
    change_note: &str,
) -> Result<bool> {
    let sampled: Vec<&SessionSummary> = if sessions.len() <= 40 {
        sessions.to_vec()
    } else {
        // Keep earliest 5, latest 20, and 15 evenly spaced across the middle so huge batch
        // topics stay focused and well within synthesis context while recording all memberships.
        let n = sessions.len();
        let mut indices = std::collections::BTreeSet::new();
        for i in 0..5 {
            indices.insert(i);
        }
        let mid_start = 5;
        let mid_end = n - 20;
        for k in 0..15 {
            let idx = mid_start + (k * (mid_end - mid_start)) / 15;
            indices.insert(idx);
        }
        for i in (n - 20)..n {
            indices.insert(i);
        }
        indices.into_iter().map(|i| sessions[i]).collect()
    };

    let all_msg_ids = collect_summary_message_ids(&sampled);
    let excerpts = load_message_excerpts(&state.pool, &all_msg_ids).await?;
    let mut valid_ids: HashSet<Uuid> = excerpts.keys().copied().collect();
    if let Some(old) = existing_md {
        let old_ids = super::extract_message_citations(old);
        if !old_ids.is_empty() {
            let verified: Vec<Uuid> =
                sqlx::query_scalar("SELECT id FROM messages WHERE id = ANY($1)")
                    .bind(&old_ids)
                    .fetch_all(&state.pool)
                    .await?;
            valid_ids.extend(verified);
        }
    }

    let dir_lines: Vec<String> = directory
        .iter()
        .map(|(sl, t, sc)| format!("- `[[{sl}]]` — **{t}**: {sc}"))
        .collect();
    let session_blocks: Vec<String> = sampled
        .iter()
        .map(|s| format_summary_for_synthesis(s, &excerpts))
        .collect();

    let sampling_note = if sampled.len() < sessions.len() {
        format!(
            " (showing {} representative sessions chronologically out of {} total)",
            sampled.len(),
            sessions.len()
        )
    } else {
        String::new()
    };
    let mut prompt = format!(
        "Target Document:\n- Slug: {slug}\n- Title: {title}\n- Canonical Scope: {scope}\n- Session count: {}{sampling_note}\n\n--- SIBLING TOPIC DIRECTORY ---\n{}\n",
        sessions.len(),
        dir_lines.join("\n")
    );
    if !ownership_rules.is_empty() {
        prompt.push_str("\n--- CANONICAL OWNERSHIP RULES ---\n");
        for r in ownership_rules {
            prompt.push_str(&format!("- {r}\n"));
        }
    }
    if let Some(old) = existing_md {
        prompt.push_str("\n--- CURRENT DOCUMENT (TO RE-SYNTHESIZE CLEANLY) ---\n");
        prompt.push_str(old);
        prompt.push('\n');
    }
    prompt.push_str("\n--- CHRONOLOGICAL SOURCE SESSIONS ---\n\n");
    prompt.push_str(&session_blocks.join("\n\n"));

    let mut clean_md = None;
    let mut last_err = None;
    for attempt in 0..2 {
        let raw = state
            .reflection_client
            .chat(
                profile,
                prompts::WIKI_SYNTHESIS_SYSTEM,
                &prompt,
                8192,
                Some(0.25),
            )
            .await?;
        match sanitize_generated_markdown(&raw, &valid_ids) {
            Ok(md) => {
                clean_md = Some(md);
                break;
            }
            Err(err) => {
                tracing::warn!(slug, %err, attempt, "generated document failed validation; retrying");
                last_err = Some(err);
            }
        }
    }
    let body_md = clean_md.ok_or_else(|| {
        last_err.unwrap_or_else(|| anyhow!("failed to generate valid Markdown for {slug}"))
    })?;
    let sids: Vec<Uuid> = sessions.iter().map(|s| s.session_id).collect();
    let (_id, created) = upsert_document_revision(
        &state.pool,
        slug,
        title,
        scope,
        kind,
        &body_md,
        change_note,
        trigger,
        &sids,
        existing_md.is_none(),
    )
    .await?;
    Ok(created)
}

async fn run_bootstrap(
    state: &Arc<AppState>,
    profile: &ReflectionConfig,
    request: &ReflectionRunRequest,
    run_id: Uuid,
) -> Result<(usize, usize, usize, String)> {
    let (since, until) = resolve_window(profile, request);
    let newly_digested = digest_pending_sessions(state, profile, since, until, 500, run_id).await?;
    let summaries = load_recent_summaries(&state.pool, since, until).await?;
    if summaries.is_empty() {
        return Ok((
            newly_digested.len(),
            0,
            0,
            "No eligible sessions found in lookback window.".into(),
        ));
    }

    let by_id: HashMap<Uuid, &SessionSummary> =
        summaries.iter().map(|s| (s.session_id, s)).collect();
    let lines: Vec<String> = summaries
        .iter()
        .map(|s| {
            let surfaces: Vec<&str> = s
                .cross_cutting_surfaces
                .iter()
                .map(|c| c.surface.as_str())
                .collect();
            format!(
                "- id={} | date={} | venture={} | topic={} | title={}\n  summary: {}\n  surfaces: [{}]",
                s.session_id,
                s.source_updated_at.format("%Y-%m-%d"),
                s.venture.as_deref().unwrap_or("Other"),
                s.specific_topic.as_deref().unwrap_or("General"),
                s.title,
                s.summary,
                surfaces.join(", ")
            )
        })
        .collect();

    let plan_val = state
        .reflection_client
        .chat_json(
            profile,
            prompts::BOOTSTRAP_ROUTE_SYSTEM,
            &lines.join("\n"),
            16384,
            Some(0.2),
        )
        .await?;
    let plan: BootstrapPlan = serde_json::from_value(plan_val)?;

    let mut seen_slugs = HashSet::new();
    let valid_topics: Vec<&PlannedTopic> = plan
        .topics
        .iter()
        .filter(|t| {
            is_valid_document_slug(&t.slug)
                && !t.title.trim().is_empty()
                && seen_slugs.insert(t.slug.clone())
        })
        .collect();
    let directory: Vec<(String, String, String)> = valid_topics
        .iter()
        .map(|t| (t.slug.clone(), t.title.clone(), t.scope.clone()))
        .collect();

    let semaphore = Arc::new(Semaphore::new(4));
    let mut join_set: JoinSet<Result<bool>> = JoinSet::new();
    for topic in valid_topics {
        let mut s_list: Vec<SessionSummary> = topic
            .session_ids
            .iter()
            .filter_map(|v| Uuid::parse_str(v).ok())
            .filter_map(|id| by_id.get(&id).copied().cloned())
            .collect();
        if s_list.is_empty() {
            continue;
        }
        s_list.sort_by_key(|s| s.source_updated_at);
        let permit = semaphore.clone().acquire_owned().await?;
        let state_c = Arc::clone(state);
        let profile_c = profile.clone();
        let slug = topic.slug.clone();
        let title = topic.title.clone();
        let scope = topic.scope.clone();
        let kind = parse_kind(&topic.kind);
        let dir_c = directory.clone();
        let rules_c = plan.canonical_ownership_rules.clone();
        join_set.spawn(async move {
            let _permit = permit;
            let refs: Vec<&SessionSummary> = s_list.iter().collect();
            let created = synthesize_and_save_topic(
                &state_c,
                &profile_c,
                &slug,
                &title,
                &scope,
                kind,
                &refs,
                &dir_c,
                &rules_c,
                None,
                RevisionTrigger::Bootstrap,
                "Initial bootstrap synthesis",
            )
            .await?;
            let sql = if created {
                "UPDATE reflection_runs SET documents_created = documents_created + 1 WHERE id = $1"
            } else {
                "UPDATE reflection_runs SET documents_updated = documents_updated + 1 WHERE id = $1"
            };
            let _ = sqlx::query(sql).bind(run_id).execute(&state_c.pool).await;
            Ok(created)
        });
    }

    let mut created_count = 0usize;
    let mut updated_count = 0usize;
    while let Some(res) = join_set.join_next().await {
        match res {
            Ok(Ok(true)) => created_count += 1,
            Ok(Ok(false)) => updated_count += 1,
            Ok(Err(err)) => return Err(err),
            Err(join_err) => return Err(anyhow!("synthesis worker panicked: {join_err}")),
        }
    }
    resync_all_document_links(&state.pool).await?;

    Ok((
        summaries.len(),
        created_count,
        updated_count,
        format!(
            "Bootstrapped {} documents from {} sessions ({} newly summarized).",
            created_count + updated_count,
            summaries.len(),
            newly_digested.len()
        ),
    ))
}

async fn run_fast(
    state: &Arc<AppState>,
    profile: &ReflectionConfig,
    request: &ReflectionRunRequest,
    run_id: Uuid,
) -> Result<(usize, usize, usize, String)> {
    let (since, until) = resolve_window(profile, request);
    let newly_digested = digest_pending_sessions(state, profile, since, until, 50, run_id).await?;
    if newly_digested.is_empty() {
        return Ok((0, 0, 0, "No newly settled sessions to reflect.".into()));
    }

    let mut docs = load_all_docs(&state.pool).await?;
    if docs.is_empty() {
        return Ok((
            newly_digested.len(),
            0,
            0,
            format!(
                "Summarized {} newly settled sessions; no existing topical documents yet (run bootstrap or wait for weekly reflection).",
                newly_digested.len()
            ),
        ));
    }

    let dir_lines: Vec<String> = docs
        .iter()
        .map(|d| format!("- `{}` — **{}**: {}", d.slug, d.title, d.scope))
        .collect();
    let dir_text = dir_lines.join("\n");
    let valid_slugs: HashSet<String> = docs.iter().map(|d| d.slug.clone()).collect();
    let mut doc_map: HashMap<String, DocHeader> =
        docs.drain(..).map(|d| (d.slug.clone(), d)).collect();

    let mut updated_slugs = HashSet::new();
    let mut total_applied_edits = 0usize;

    for summary in &newly_digested {
        let cc_str: Vec<String> = summary
            .cross_cutting_surfaces
            .iter()
            .map(|c| format!("{}: {}", c.surface, c.note))
            .collect();
        let route_prompt = format!(
            "EXISTING TOPIC DIRECTORY:\n{dir_text}\n\nNEWLY SETTLED SESSION:\nDate: {} | Title: {} | Venture: {} | Topic: {}\nSummary: {}\nWork patterns: {}\nCross-cutting surfaces: {}",
            summary.source_updated_at.format("%Y-%m-%d"),
            summary.title,
            summary.venture.as_deref().unwrap_or("Other"),
            summary.specific_topic.as_deref().unwrap_or("General"),
            summary.summary,
            summary.work_patterns.join(", "),
            cc_str.join("; ")
        );
        let route_val = match state
            .reflection_client
            .chat_json(
                profile,
                prompts::FAST_ROUTE_SYSTEM,
                &route_prompt,
                512,
                Some(0.1),
            )
            .await
        {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!(session_id = %summary.session_id, %err, "fast-loop routing failed");
                continue;
            }
        };
        let route: FastRouteResult = serde_json::from_value(route_val).unwrap_or(FastRouteResult {
            matched_slugs: Vec::new(),
        });
        let matched: Vec<String> = route
            .matched_slugs
            .into_iter()
            .filter(|sl| valid_slugs.contains(sl))
            .collect();
        if matched.is_empty() {
            continue;
        }

        let msg_ids = collect_summary_message_ids(&[summary]);
        let excerpts = load_message_excerpts(&state.pool, &msg_ids).await?;
        let s_block = format_summary_for_synthesis(summary, &excerpts);

        for slug in matched {
            let Some(doc) = doc_map.get_mut(&slug) else {
                continue;
            };
            let patch_prompt = format!(
                "TARGET DOCUMENT SLUG: {}\nSIBLING DIRECTORY (for [[slug]] links):\n{dir_text}\n\n--- CURRENT DOCUMENT (v{}) ---\n{}\n\n--- NEWLY SETTLED SESSION TO FOLD IN ---\n{s_block}",
                doc.slug, doc.version, doc.body_md
            );
            let patch_val = match state
                .reflection_client
                .chat_json(
                    profile,
                    prompts::FAST_PATCH_SYSTEM,
                    &patch_prompt,
                    4096,
                    Some(0.15),
                )
                .await
            {
                Ok(v) => v,
                Err(err) => {
                    tracing::warn!(slug = %doc.slug, %err, "fast-loop patch generation failed");
                    continue;
                }
            };
            let patch: FastPatchResult = match serde_json::from_value(patch_val) {
                Ok(p) => p,
                Err(_) => continue,
            };
            let (patched_raw, applied, _missed) = apply_surgical_edits(&doc.body_md, &patch.edits);
            if applied == 0 {
                continue;
            }

            // Verify all message citations in the patched document exist in PostgreSQL.
            let cited = super::extract_message_citations(&patched_raw);
            let valid_ids: HashSet<Uuid> = if cited.is_empty() {
                HashSet::new()
            } else {
                sqlx::query_scalar("SELECT id FROM messages WHERE id = ANY($1)")
                    .bind(&cited)
                    .fetch_all(&state.pool)
                    .await?
                    .into_iter()
                    .collect()
            };
            let clean_md = match sanitize_generated_markdown(&patched_raw, &valid_ids) {
                Ok(md) => md,
                Err(err) => {
                    tracing::warn!(slug = %doc.slug, %err, "patched document failed validation; skipping");
                    continue;
                }
            };

            let note = if patch.change_note.trim().is_empty() {
                format!("Folded session {}", summary.title)
            } else {
                patch.change_note.trim().to_owned()
            };
            upsert_document_revision(
                &state.pool,
                &doc.slug,
                &doc.title,
                &doc.scope,
                doc.kind,
                &clean_md,
                &note,
                RevisionTrigger::Fast,
                &[summary.session_id],
                false,
            )
            .await?;

            doc.body_md = clean_md;
            doc.version += 1;
            doc.session_count += 1;
            updated_slugs.insert(doc.slug.clone());
            total_applied_edits += applied;
        }
    }

    Ok((
        newly_digested.len(),
        0,
        updated_slugs.len(),
        format!(
            "Summarized {} settled sessions; updated {} topical docs with {} surgical edits.",
            newly_digested.len(),
            updated_slugs.len(),
            total_applied_edits
        ),
    ))
}

async fn run_slow(
    state: &Arc<AppState>,
    profile: &ReflectionConfig,
    request: &ReflectionRunRequest,
    run_id: Uuid,
) -> Result<(usize, usize, usize, String)> {
    let (since, until) = resolve_window(profile, request);
    let _newly_digested =
        digest_pending_sessions(state, profile, since, until, 500, run_id).await?;

    let summaries = load_recent_summaries(&state.pool, since, until).await?;
    if summaries.is_empty() {
        return Ok((
            0,
            0,
            0,
            "No recent session summaries for weekly reflection.".into(),
        ));
    }

    let docs = load_all_docs(&state.pool).await?;
    if docs.is_empty() {
        return run_bootstrap(state, profile, request, run_id).await;
    }

    let by_id: HashMap<Uuid, &SessionSummary> =
        summaries.iter().map(|s| (s.session_id, s)).collect();
    let doc_by_slug: HashMap<String, &DocHeader> =
        docs.iter().map(|d| (d.slug.clone(), d)).collect();

    // Load current session->doc memberships for visibility in the global scan.
    let pairs = sqlx::query(
        "SELECT ds.session_id, d.slug
         FROM document_sessions ds JOIN documents d ON d.id = ds.document_id",
    )
    .fetch_all(&state.pool)
    .await?;
    let mut current_docs_by_session: HashMap<Uuid, Vec<String>> = HashMap::new();
    for row in pairs {
        let sid: Uuid = row.try_get("session_id")?;
        let slug: String = row.try_get("slug")?;
        current_docs_by_session.entry(sid).or_default().push(slug);
    }

    let existing_lines: Vec<String> = docs
        .iter()
        .map(|d| {
            format!(
                "- `{}` (**{}**, {}): {} [{} sessions, ~{} words, v{}]",
                d.slug,
                d.title,
                d.kind,
                d.scope,
                d.session_count,
                d.body_md.split_whitespace().count(),
                d.version
            )
        })
        .collect();

    let summary_lines: Vec<String> = summaries
        .iter()
        .map(|s| {
            let cur = current_docs_by_session
                .get(&s.session_id)
                .map(|v| v.join(", "))
                .unwrap_or_default();
            let cc: Vec<String> = s
                .cross_cutting_surfaces
                .iter()
                .map(|c| format!("{} ({})", c.surface, c.note))
                .collect();
            format!(
                "- id={} | date={} | current_docs=[{cur}] | venture={} | title={}\n  summary: {}\n  cross_cutting_surfaces: {}",
                s.session_id,
                s.source_updated_at.format("%Y-%m-%d"),
                s.venture.as_deref().unwrap_or("Other"),
                s.title,
                s.summary,
                if cc.is_empty() {
                    "none".into()
                } else {
                    cc.join("; ")
                }
            )
        })
        .collect();

    let prompt = format!(
        "CURRENT TOPIC DIRECTORY:\n{}\n\nALL {} RECENT SESSION SUMMARIES:\n{}",
        existing_lines.join("\n"),
        summaries.len(),
        summary_lines.join("\n")
    );
    let plan_val = state
        .reflection_client
        .chat_json(
            profile,
            prompts::WEEKLY_EVOLUTION_SYSTEM,
            &prompt,
            16384,
            Some(0.2),
        )
        .await?;
    let plan: WeeklyPlan = serde_json::from_value(plan_val)?;

    let mut directory: Vec<(String, String, String)> = Vec::new();
    let mut seen_slugs = HashSet::new();
    for t in plan
        .updated_existing_topics
        .iter()
        .chain(plan.new_topics.iter())
    {
        if is_valid_document_slug(&t.slug) && seen_slugs.insert(t.slug.clone()) {
            directory.push((t.slug.clone(), t.title.clone(), t.scope.clone()));
        }
    }
    // Keep any existing docs not explicitly listed in directory for valid wiki linking.
    for d in &docs {
        if seen_slugs.insert(d.slug.clone()) {
            directory.push((d.slug.clone(), d.title.clone(), d.scope.clone()));
        }
    }

    let semaphore = Arc::new(Semaphore::new(4));
    let mut join_set: JoinSet<Result<bool>> = JoinSet::new();
    let mut queued_slugs = HashSet::new();

    for t in &plan.updated_existing_topics {
        if !t.needs_resynthesis
            || !is_valid_document_slug(&t.slug)
            || !queued_slugs.insert(t.slug.clone())
        {
            continue;
        }
        let mut s_list: Vec<SessionSummary> = t
            .session_ids
            .iter()
            .filter_map(|v| Uuid::parse_str(v).ok())
            .filter_map(|id| by_id.get(&id).copied().cloned())
            .collect();
        if s_list.is_empty() {
            continue;
        }
        s_list.sort_by_key(|s| s.source_updated_at);
        let permit = semaphore.clone().acquire_owned().await?;
        let state_c = Arc::clone(state);
        let profile_c = profile.clone();
        let slug = t.slug.clone();
        let title = t.title.clone();
        let scope = t.scope.clone();
        let kind = parse_kind(&t.kind);
        let dir_c = directory.clone();
        let rules_c = plan.canonical_ownership_rules.clone();
        let existing_md = doc_by_slug.get(&t.slug).map(|d| d.body_md.clone());
        join_set.spawn(async move {
            let _permit = permit;
            let refs: Vec<&SessionSummary> = s_list.iter().collect();
            let created = synthesize_and_save_topic(
                &state_c,
                &profile_c,
                &slug,
                &title,
                &scope,
                kind,
                &refs,
                &dir_c,
                &rules_c,
                existing_md.as_deref(),
                RevisionTrigger::Slow,
                "Weekly deep re-synthesis and graph deduplication",
            )
            .await?;
            let sql = if created {
                "UPDATE reflection_runs SET documents_created = documents_created + 1 WHERE id = $1"
            } else {
                "UPDATE reflection_runs SET documents_updated = documents_updated + 1 WHERE id = $1"
            };
            let _ = sqlx::query(sql).bind(run_id).execute(&state_c.pool).await;
            Ok(created)
        });
    }

    for t in &plan.new_topics {
        if !is_valid_document_slug(&t.slug)
            || t.title.trim().is_empty()
            || !queued_slugs.insert(t.slug.clone())
        {
            continue;
        }
        let mut s_list: Vec<SessionSummary> = t
            .session_ids
            .iter()
            .filter_map(|v| Uuid::parse_str(v).ok())
            .filter_map(|id| by_id.get(&id).copied().cloned())
            .collect();
        if s_list.is_empty() {
            continue;
        }
        s_list.sort_by_key(|s| s.source_updated_at);
        let permit = semaphore.clone().acquire_owned().await?;
        let state_c = Arc::clone(state);
        let profile_c = profile.clone();
        let slug = t.slug.clone();
        let title = t.title.clone();
        let scope = t.scope.clone();
        let kind = parse_kind(&t.kind);
        let dir_c = directory.clone();
        let rules_c = plan.canonical_ownership_rules.clone();
        let existing_md = doc_by_slug.get(&t.slug).map(|d| d.body_md.clone());
        join_set.spawn(async move {
            let _permit = permit;
            let refs: Vec<&SessionSummary> = s_list.iter().collect();
            let created = synthesize_and_save_topic(
                &state_c,
                &profile_c,
                &slug,
                &title,
                &scope,
                kind,
                &refs,
                &dir_c,
                &rules_c,
                existing_md.as_deref(),
                RevisionTrigger::Slow,
                "Spawned by weekly reflection",
            )
            .await?;
            let sql = if created {
                "UPDATE reflection_runs SET documents_created = documents_created + 1 WHERE id = $1"
            } else {
                "UPDATE reflection_runs SET documents_updated = documents_updated + 1 WHERE id = $1"
            };
            let _ = sqlx::query(sql).bind(run_id).execute(&state_c.pool).await;
            Ok(created)
        });
    }

    let mut created_count = 0usize;
    let mut updated_count = 0usize;
    while let Some(res) = join_set.join_next().await {
        match res {
            Ok(Ok(true)) => created_count += 1,
            Ok(Ok(false)) => updated_count += 1,
            Ok(Err(err)) => return Err(err),
            Err(join_err) => return Err(anyhow!("slow synthesis worker panicked: {join_err}")),
        }
    }

    resync_all_document_links(&state.pool).await?;

    let summary = if plan.reasoning.trim().is_empty() {
        format!(
            "Weekly reflection scanned {} summaries: {} created, {} re-synthesized.",
            summaries.len(),
            created_count,
            updated_count
        )
    } else {
        plan.reasoning
    };
    Ok((summaries.len(), created_count, updated_count, summary))
}

async fn next_scheduled_mode(
    pool: &PgPool,
    profile: &ReflectionConfig,
) -> sqlx::Result<Option<ReflectionMode>> {
    let doc_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM documents")
        .fetch_one(pool)
        .await?;
    let last_bootstrap: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT MAX(started_at) FROM reflection_runs WHERE mode = 'bootstrap' AND status = 'completed'",
    )
    .fetch_one(pool)
    .await?;

    if doc_count == 0 && last_bootstrap.is_none() {
        let settled_before = Utc::now() - ChronoDuration::minutes(i64::from(profile.idle_minutes));
        let since = Utc::now() - ChronoDuration::days(i64::from(profile.lookback_days));
        let eligible: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sessions WHERE updated_at >= $1 AND updated_at <= $2",
        )
        .bind(since)
        .bind(settled_before)
        .fetch_one(pool)
        .await?;
        if eligible > 0 {
            return Ok(Some(ReflectionMode::Bootstrap));
        }
        return Ok(None);
    }

    let last_slow: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT MAX(started_at) FROM reflection_runs WHERE mode IN ('slow', 'bootstrap')",
    )
    .fetch_one(pool)
    .await?;
    let slow_due = last_slow.is_none_or(|t| {
        Utc::now() - t >= ChronoDuration::hours(i64::from(profile.slow_interval_hours))
    });
    if slow_due {
        return Ok(Some(ReflectionMode::Slow));
    }

    let last_fast: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT MAX(started_at) FROM reflection_runs WHERE mode IN ('fast', 'slow', 'bootstrap')",
    )
    .fetch_one(pool)
    .await?;
    let fast_due = last_fast.is_none_or(|t| {
        Utc::now() - t >= ChronoDuration::minutes(i64::from(profile.fast_interval_minutes))
    });
    if fast_due {
        return Ok(Some(ReflectionMode::Fast));
    }
    Ok(None)
}

/// Background scheduler loop spawned inside `sessiondb-server::serve`.
pub(crate) async fn run(state: Arc<AppState>, mut stop: watch::Receiver<bool>) {
    // Reconcile any orphaned 'running' rows left by a previous abrupt server shutdown.
    let _ = sqlx::query(
        "UPDATE reflection_runs
         SET status = 'failed', error = 'interrupted by server restart', finished_at = now()
         WHERE status = 'running'",
    )
    .execute(&state.pool)
    .await;

    loop {
        tokio::select! {
            biased;
            _ = stop.changed() => break,
            _ = tokio::time::sleep(Duration::from_secs(60)) => {}
        }
        let Some(config) = state.config.enabled_reflection().cloned() else {
            continue;
        };
        let mode = match next_scheduled_mode(&state.pool, &config).await {
            Ok(Some(m)) => m,
            Ok(None) => continue,
            Err(error) => {
                tracing::warn!(%error, "reflection schedule check failed");
                continue;
            }
        };
        let req = ReflectionRunRequest {
            mode,
            lookback_days: None,
            until_days: None,
            idle_minutes: None,
            wait: true,
        };
        if let Err(error) = execute_run(state.clone(), config, req).await {
            tracing::warn!(%error, %mode, "scheduled reflection run failed");
        }
    }
}
