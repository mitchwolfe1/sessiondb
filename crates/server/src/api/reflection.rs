use super::*;
use crate::reflection;
use sessiondb_types::{
    ListOptions, ReflectionRun, ReflectionRunRequest, ReflectionRunStatus, ReflectionStatus,
};
use std::sync::atomic::Ordering;

pub(super) async fn status(
    State(state): State<Arc<AppState>>,
) -> ApiResult<Json<ReflectionStatus>> {
    let summarized: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM session_summaries WHERE NOT skipped")
            .fetch_one(&state.pool)
            .await?;
    let docs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM documents")
        .fetch_one(&state.pool)
        .await?;
    let last_fast: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT MAX(finished_at) FROM reflection_runs WHERE mode = 'fast' AND status = 'completed'",
    )
    .fetch_one(&state.pool)
    .await?;
    let last_slow: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT MAX(finished_at) FROM reflection_runs WHERE mode IN ('slow', 'bootstrap') AND status = 'completed'",
    )
    .fetch_one(&state.pool)
    .await?;

    let cfg = state.config.reflection.as_ref();
    Ok(Json(ReflectionStatus {
        enabled: cfg.is_some_and(|c| c.enabled),
        running: state.reflection_running.load(Ordering::SeqCst),
        base_url: cfg.map(|c| c.base_url_str()),
        model: cfg.map(|c| c.model.clone()),
        reasoning_effort: cfg.and_then(|c| c.reasoning_effort.clone()),
        temperature: cfg.map(|c| c.temperature),
        timeout_seconds: cfg.map(|c| c.timeout_seconds),
        idle_minutes: cfg.map(|c| c.idle_minutes),
        fast_interval_minutes: cfg.map(|c| c.fast_interval_minutes),
        slow_interval_hours: cfg.map(|c| c.slow_interval_hours),
        lookback_days: cfg.map(|c| c.lookback_days),
        credential_configured: reflection::credential().is_some(),
        summarized_sessions: summarized.max(0) as u64,
        document_count: docs.max(0) as u64,
        last_fast_run_at: last_fast,
        last_slow_run_at: last_slow,
    }))
}

pub(super) async fn list_runs(
    State(state): State<Arc<AppState>>,
    ApiQuery(options): ApiQuery<ListOptions>,
) -> ApiResult<Json<Page<ReflectionRun>>> {
    let scope_key = scope("reflection_runs")?;
    let cursor = decode_cursor(options.cursor.as_deref(), &scope_key)?;
    let size = limit(options.limit)?;

    let rows = sqlx::query(
        "SELECT * FROM reflection_runs
         WHERE $1::timestamptz IS NULL OR (started_at, id) < ($1, $2)
         ORDER BY started_at DESC, id DESC
         LIMIT $3",
    )
    .bind(cursor.as_ref().and_then(|c| c.time))
    .bind(cursor.map(|c| c.id))
    .bind(size as i64 + 1)
    .fetch_all(&state.pool)
    .await?;

    let mut data = rows
        .iter()
        .map(reflection::run_from_row)
        .collect::<sqlx::Result<Vec<_>>>()?;
    let more = data.len() > size;
    data.truncate(size);
    let next_cursor = if more {
        data.last()
            .map(|r| {
                encode_cursor(Cursor {
                    scope: scope_key,
                    id: r.id,
                    time: Some(r.started_at),
                })
            })
            .transpose()?
    } else {
        None
    };
    Ok(Json(Page { data, next_cursor }))
}

pub(super) async fn trigger_run(
    State(state): State<Arc<AppState>>,
    ApiJson(request): ApiJson<ReflectionRunRequest>,
) -> ApiResult<Response> {
    if let Some(d) = request.lookback_days
        && !(1..=365).contains(&d)
    {
        return Err(ApiError::bad(
            "invalid_request",
            "lookback_days must be between 1 and 365.",
        ));
    }
    if let Some(m) = request.idle_minutes
        && m > 1440
    {
        return Err(ApiError::bad(
            "invalid_request",
            "idle_minutes must be between 0 and 1440.",
        ));
    }
    let Some(cfg) = state.config.enabled_reflection().cloned() else {
        return Err(ApiError::conflict(
            "reflection_not_configured",
            "Add and enable a [reflection] section in server.toml before running reflection.",
        ));
    };

    if request.wait {
        match reflection::execute_run(state, cfg, request).await {
            Ok(run) => Ok((StatusCode::OK, Json(run)).into_response()),
            Err(err) if err.to_string().contains("reflection_run_in_progress") => {
                Err(ApiError::conflict(
                    "reflection_run_in_progress",
                    "Another reflection run is already in progress.",
                ))
            }
            Err(err) => Err(ApiError::internal(err)),
        }
    } else {
        if state.reflection_running.load(Ordering::SeqCst) {
            return Err(ApiError::conflict(
                "reflection_run_in_progress",
                "Another reflection run is already in progress.",
            ));
        }
        let placeholder = ReflectionRun {
            id: Uuid::new_v4(),
            model: Some(cfg.model.clone()),
            mode: request.mode,
            status: ReflectionRunStatus::Running,
            sessions_processed: 0,
            documents_created: 0,
            documents_updated: 0,
            summary: Some("Reflection run queued in background.".into()),
            error: None,
            started_at: Utc::now(),
            finished_at: None,
        };
        let state_bg = state.clone();
        tokio::spawn(async move {
            if let Err(err) = reflection::execute_run(state_bg, cfg, request).await {
                tracing::warn!(%err, "background triggered reflection run failed");
            }
        });
        Ok((StatusCode::ACCEPTED, Json(placeholder)).into_response())
    }
}
