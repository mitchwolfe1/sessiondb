use super::*;
use crate::reflection;
use sessiondb_types::{
    Document, DocumentCreate, DocumentKind, DocumentLinkRef, DocumentListOptions, DocumentRevision,
    DocumentRevisionSummary, DocumentSummary, DocumentUpdate, ListOptions, RevisionTrigger,
    SessionSummary, is_valid_document_slug,
};
use std::collections::HashMap;

fn parse_doc_kind(raw: &str) -> DocumentKind {
    raw.parse().unwrap_or(DocumentKind::Domain)
}

fn parse_trigger(raw: &str) -> RevisionTrigger {
    raw.parse().unwrap_or(RevisionTrigger::Manual)
}

fn validate_doc_fields(
    title: &str,
    scope: &str,
    body_md: &str,
    change_note: &str,
) -> ApiResult<()> {
    if title.trim().is_empty()
        || title.len() > 256
        || title.chars().any(char::is_control)
        || scope.len() > 2048
        || scope.contains('\0')
        || body_md.trim().is_empty()
        || body_md.len() > 2 * 1024 * 1024
        || body_md.contains('\0')
        || change_note.len() > 1024
        || change_note.contains('\0')
    {
        return Err(ApiError::bad(
            "invalid_document",
            "Provide a non-empty title, body_md, and valid document metadata.",
        ));
    }
    Ok(())
}

async fn load_document_by_slug(pool: &sqlx::PgPool, slug: &str) -> ApiResult<Document> {
    let row = sqlx::query(
        "SELECT id, slug, title, scope, kind, body_md, version, created_at, updated_at
         FROM documents WHERE slug = $1",
    )
    .bind(slug)
    .fetch_optional(pool)
    .await?
    .ok_or_else(ApiError::not_found)?;

    let id: Uuid = row.try_get("id")?;
    let source_session_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT ds.session_id
         FROM document_sessions ds
         JOIN sessions s ON s.id = ds.session_id
         WHERE ds.document_id = $1
         ORDER BY s.updated_at ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let outgoing_rows = sqlx::query(
        "SELECT d.slug, d.title, d.kind
         FROM document_links l
         JOIN documents d ON d.id = l.target_document_id
         WHERE l.source_document_id = $1
         ORDER BY d.slug ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let links_to: Vec<DocumentLinkRef> = outgoing_rows
        .into_iter()
        .map(|r| {
            let kind: String = r.try_get("kind")?;
            Ok(DocumentLinkRef {
                slug: r.try_get("slug")?,
                title: r.try_get("title")?,
                kind: parse_doc_kind(&kind),
            })
        })
        .collect::<sqlx::Result<Vec<_>>>()?;

    let incoming_rows = sqlx::query(
        "SELECT d.slug, d.title, d.kind
         FROM document_links l
         JOIN documents d ON d.id = l.source_document_id
         WHERE l.target_document_id = $1
         ORDER BY d.slug ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let referenced_by: Vec<DocumentLinkRef> = incoming_rows
        .into_iter()
        .map(|r| {
            let kind: String = r.try_get("kind")?;
            Ok(DocumentLinkRef {
                slug: r.try_get("slug")?,
                title: r.try_get("title")?,
                kind: parse_doc_kind(&kind),
            })
        })
        .collect::<sqlx::Result<Vec<_>>>()?;

    let kind: String = row.try_get("kind")?;
    let session_count = source_session_ids.len() as u64;
    Ok(Document {
        id,
        slug: row.try_get("slug")?,
        title: row.try_get("title")?,
        scope: row.try_get("scope")?,
        kind: parse_doc_kind(&kind),
        body_md: row.try_get("body_md")?,
        version: row.try_get::<i32, _>("version")? as u32,
        session_count,
        source_session_ids,
        links_to,
        referenced_by,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

pub(super) async fn list(
    State(state): State<Arc<AppState>>,
    ApiQuery(options): ApiQuery<DocumentListOptions>,
) -> ApiResult<Json<Page<DocumentSummary>>> {
    let q_clean = options
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let scope_key = scope(("documents", &q_clean, options.kind))?;
    let cursor = decode_cursor(options.cursor.as_deref(), &scope_key)?;
    let size = limit(options.limit)?;

    let rows = if let Some(ref q) = q_clean {
        sqlx::query(
            "SELECT d.id, d.slug, d.title, d.scope, d.kind, d.version, d.created_at, d.updated_at,
                    COUNT(ds.session_id) AS session_count
             FROM documents d
             LEFT JOIN document_sessions ds ON ds.document_id = d.id
             WHERE ($1::text IS NULL OR d.kind = $1)
               AND d.search_vector @@ websearch_to_tsquery('english', $2)
               AND ($3::uuid IS NULL OR d.id > $3)
             GROUP BY d.id
             ORDER BY ts_rank_cd(d.search_vector, websearch_to_tsquery('english', $2)) DESC, d.updated_at DESC, d.id ASC
             LIMIT $4",
        )
        .bind(options.kind.map(|k| k.as_str()))
        .bind(q)
        .bind(cursor.map(|c| c.id))
        .bind(size as i64 + 1)
        .fetch_all(&state.pool)
        .await?
    } else {
        sqlx::query(
            "SELECT d.id, d.slug, d.title, d.scope, d.kind, d.version, d.created_at, d.updated_at,
                    COUNT(ds.session_id) AS session_count
             FROM documents d
             LEFT JOIN document_sessions ds ON ds.document_id = d.id
             WHERE ($1::text IS NULL OR d.kind = $1)
               AND ($2::timestamptz IS NULL OR (d.updated_at, d.id) < ($2, $3))
             GROUP BY d.id
             ORDER BY d.updated_at DESC, d.id DESC
             LIMIT $4",
        )
        .bind(options.kind.map(|k| k.as_str()))
        .bind(cursor.as_ref().and_then(|c| c.time))
        .bind(cursor.map(|c| c.id))
        .bind(size as i64 + 1)
        .fetch_all(&state.pool)
        .await?
    };

    let mut ids = Vec::with_capacity(rows.len());
    for row in &rows {
        ids.push(row.try_get::<Uuid, _>("id")?);
    }

    let mut outgoing_map: HashMap<Uuid, Vec<String>> = HashMap::new();
    let mut incoming_map: HashMap<Uuid, Vec<String>> = HashMap::new();
    if !ids.is_empty() {
        let out_rows = sqlx::query(
            "SELECT l.source_document_id, d.slug
             FROM document_links l JOIN documents d ON d.id = l.target_document_id
             WHERE l.source_document_id = ANY($1)
             ORDER BY d.slug ASC",
        )
        .bind(&ids)
        .fetch_all(&state.pool)
        .await?;
        for r in out_rows {
            outgoing_map
                .entry(r.try_get("source_document_id")?)
                .or_default()
                .push(r.try_get("slug")?);
        }

        let in_rows = sqlx::query(
            "SELECT l.target_document_id, d.slug
             FROM document_links l JOIN documents d ON d.id = l.source_document_id
             WHERE l.target_document_id = ANY($1)
             ORDER BY d.slug ASC",
        )
        .bind(&ids)
        .fetch_all(&state.pool)
        .await?;
        for r in in_rows {
            incoming_map
                .entry(r.try_get("target_document_id")?)
                .or_default()
                .push(r.try_get("slug")?);
        }
    }

    let mut data = Vec::with_capacity(rows.len());
    for row in rows {
        let id: Uuid = row.try_get("id")?;
        let kind: String = row.try_get("kind")?;
        data.push(DocumentSummary {
            id,
            slug: row.try_get("slug")?,
            title: row.try_get("title")?,
            scope: row.try_get("scope")?,
            kind: parse_doc_kind(&kind),
            version: row.try_get::<i32, _>("version")? as u32,
            session_count: row.try_get::<i64, _>("session_count")?.max(0) as u64,
            links_to: outgoing_map.remove(&id).unwrap_or_default(),
            referenced_by: incoming_map.remove(&id).unwrap_or_default(),
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        });
    }

    let more = data.len() > size;
    data.truncate(size);
    let next_cursor = if more {
        data.last()
            .map(|d| {
                encode_cursor(Cursor {
                    scope: scope_key,
                    id: d.id,
                    time: if q_clean.is_none() {
                        Some(d.updated_at)
                    } else {
                        None
                    },
                })
            })
            .transpose()?
    } else {
        None
    };

    Ok(Json(Page { data, next_cursor }))
}

pub(super) async fn get(
    State(state): State<Arc<AppState>>,
    ApiPath(slug): ApiPath<String>,
) -> ApiResult<Json<Document>> {
    if !is_valid_document_slug(&slug) {
        return Err(ApiError::bad(
            "invalid_slug",
            "Document slugs must use lowercase letters, digits, and hyphens.",
        ));
    }
    Ok(Json(load_document_by_slug(&state.pool, &slug).await?))
}

pub(super) async fn create(
    State(state): State<Arc<AppState>>,
    ApiJson(input): ApiJson<DocumentCreate>,
) -> ApiResult<Response> {
    if !is_valid_document_slug(&input.slug) {
        return Err(ApiError::bad(
            "invalid_slug",
            "Document slugs must be 1 to 128 lowercase letters, digits, or hyphens starting with a letter or digit.",
        ));
    }
    validate_doc_fields(
        &input.title,
        &input.scope,
        &input.body_md,
        &input.change_note,
    )?;

    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT FROM documents WHERE slug = $1)")
        .bind(&input.slug)
        .fetch_one(&state.pool)
        .await?;
    if exists {
        return Err(ApiError::conflict(
            "document_exists",
            "A topical document with this slug already exists.",
        ));
    }

    let note = if input.change_note.trim().is_empty() {
        "Created manually".to_owned()
    } else {
        input.change_note.trim().to_owned()
    };
    reflection::upsert_document_revision(
        &state.pool,
        &input.slug,
        input.title.trim(),
        input.scope.trim(),
        input.kind,
        &reflection::normalize_message_urls(&input.body_md),
        &note,
        RevisionTrigger::Manual,
        &input.source_session_ids,
        true,
    )
    .await
    .map_err(ApiError::internal)?;

    // Also refresh incoming links from existing docs that already referenced [[slug]].
    let _ = reflection::resync_all_document_links(&state.pool).await;

    let doc = load_document_by_slug(&state.pool, &input.slug).await?;
    let location = format!(
        "{}/v1/docs/{}",
        state.config.public_url.as_str().trim_end_matches('/'),
        doc.slug
    );
    Ok((
        StatusCode::CREATED,
        [(header::LOCATION, location)],
        Json(doc),
    )
        .into_response())
}

pub(super) async fn update(
    State(state): State<Arc<AppState>>,
    ApiPath(slug): ApiPath<String>,
    ApiJson(patch): ApiJson<DocumentUpdate>,
) -> ApiResult<Json<Document>> {
    if !is_valid_document_slug(&slug) {
        return Err(ApiError::bad(
            "invalid_slug",
            "Document slugs must use lowercase letters, digits, and hyphens.",
        ));
    }
    let current = load_document_by_slug(&state.pool, &slug).await?;
    if let Some(expected) = patch.expected_version
        && expected != current.version
    {
        return Err(ApiError::conflict(
            "document_version_conflict",
            format!("Document version is {}, not {expected}.", current.version),
        ));
    }

    let title = patch.title.unwrap_or(current.title);
    let scope = patch.scope.unwrap_or(current.scope);
    let kind = patch.kind.unwrap_or(current.kind);
    let body_md = patch
        .body_md
        .map(|b| reflection::normalize_message_urls(&b))
        .unwrap_or(current.body_md);
    let change_note = patch
        .change_note
        .unwrap_or_else(|| "Updated manually".to_owned());
    validate_doc_fields(&title, &scope, &body_md, &change_note)?;

    let (sessions, replace) = match patch.source_session_ids {
        Some(ids) => (ids, true),
        None => (Vec::new(), false),
    };
    reflection::upsert_document_revision(
        &state.pool,
        &slug,
        title.trim(),
        scope.trim(),
        kind,
        &body_md,
        change_note.trim(),
        RevisionTrigger::Manual,
        &sessions,
        replace,
    )
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(load_document_by_slug(&state.pool, &slug).await?))
}

pub(super) async fn delete(
    State(state): State<Arc<AppState>>,
    ApiPath(slug): ApiPath<String>,
) -> ApiResult<StatusCode> {
    if !is_valid_document_slug(&slug) {
        return Err(ApiError::bad(
            "invalid_slug",
            "Document slugs must use lowercase letters, digits, and hyphens.",
        ));
    }
    let res = sqlx::query("DELETE FROM documents WHERE slug = $1")
        .bind(&slug)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn revisions(
    State(state): State<Arc<AppState>>,
    ApiPath(slug): ApiPath<String>,
    ApiQuery(options): ApiQuery<ListOptions>,
) -> ApiResult<Json<Page<DocumentRevisionSummary>>> {
    if !is_valid_document_slug(&slug) {
        return Err(ApiError::bad(
            "invalid_slug",
            "Document slugs must use lowercase letters, digits, and hyphens.",
        ));
    }
    let doc_id: Uuid = sqlx::query_scalar("SELECT id FROM documents WHERE slug = $1")
        .bind(&slug)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(ApiError::not_found)?;

    let scope_key = scope(("document_revisions", doc_id))?;
    let cursor = decode_cursor(options.cursor.as_deref(), &scope_key)?;
    let size = limit(options.limit)?;

    let rows = sqlx::query(
        "SELECT id, document_id, version, title, scope, change_note, trigger_kind, source_session_ids, created_at
         FROM document_revisions
         WHERE document_id = $1
           AND ($2::timestamptz IS NULL OR (created_at, id) < ($2, $3))
         ORDER BY version DESC, id DESC
         LIMIT $4",
    )
    .bind(doc_id)
    .bind(cursor.as_ref().and_then(|c| c.time))
    .bind(cursor.map(|c| c.id))
    .bind(size as i64 + 1)
    .fetch_all(&state.pool)
    .await?;

    let mut data: Vec<DocumentRevisionSummary> = rows
        .into_iter()
        .map(|r| {
            let trig: String = r.try_get("trigger_kind")?;
            Ok(DocumentRevisionSummary {
                id: r.try_get("id")?,
                document_id: r.try_get("document_id")?,
                version: r.try_get::<i32, _>("version")? as u32,
                title: r.try_get("title")?,
                scope: r.try_get("scope")?,
                change_note: r.try_get("change_note")?,
                trigger_kind: parse_trigger(&trig),
                source_session_ids: r.try_get("source_session_ids")?,
                created_at: r.try_get("created_at")?,
            })
        })
        .collect::<sqlx::Result<Vec<_>>>()?;

    let more = data.len() > size;
    data.truncate(size);
    let next_cursor = if more {
        data.last()
            .map(|r| {
                encode_cursor(Cursor {
                    scope: scope_key,
                    id: r.id,
                    time: Some(r.created_at),
                })
            })
            .transpose()?
    } else {
        None
    };

    Ok(Json(Page { data, next_cursor }))
}

pub(super) async fn revision_get(
    State(state): State<Arc<AppState>>,
    ApiPath((slug, version)): ApiPath<(String, u32)>,
) -> ApiResult<Json<DocumentRevision>> {
    if !is_valid_document_slug(&slug) || version == 0 {
        return Err(ApiError::bad(
            "invalid_path",
            "Provide a valid document slug and positive version number.",
        ));
    }
    let row = sqlx::query(
        "SELECT r.id, r.document_id, r.version, r.title, r.scope, r.body_md,
                r.change_note, r.trigger_kind, r.source_session_ids, r.created_at
         FROM document_revisions r
         JOIN documents d ON d.id = r.document_id
         WHERE d.slug = $1 AND r.version = $2",
    )
    .bind(&slug)
    .bind(version as i32)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(ApiError::not_found)?;

    let trig: String = row.try_get("trigger_kind")?;
    Ok(Json(DocumentRevision {
        id: row.try_get("id")?,
        document_id: row.try_get("document_id")?,
        version: row.try_get::<i32, _>("version")? as u32,
        title: row.try_get("title")?,
        scope: row.try_get("scope")?,
        body_md: row.try_get("body_md")?,
        change_note: row.try_get("change_note")?,
        trigger_kind: parse_trigger(&trig),
        source_session_ids: row.try_get("source_session_ids")?,
        created_at: row.try_get("created_at")?,
    }))
}

pub(super) async fn session_summary(
    State(state): State<Arc<AppState>>,
    ApiPath(session_id): ApiPath<Uuid>,
) -> ApiResult<Json<SessionSummary>> {
    let row = sqlx::query("SELECT * FROM session_summaries WHERE session_id = $1")
        .bind(session_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(reflection::worker::summary_from_row(&row)?))
}
