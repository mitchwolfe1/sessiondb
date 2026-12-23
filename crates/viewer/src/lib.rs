//! Read-only loopback web viewer for SessionDB.
//!
//! Fetches sessions, messages, search results, and artifacts through `sessiondb-client`
//! so browsers on the local workstation can inspect history without storing server keys.

use anyhow::{Context as _, Result};
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sessiondb_client::Client;
use sessiondb_types::*;
use std::{
    future::Future,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
};
use tokio::{net::TcpListener, sync::RwLock};
use uuid::Uuid;

/// Default TCP port for the loopback viewer.
pub const DEFAULT_PORT: u16 = 6768;

/// Maximum artifact payload buffered by the local viewer (32 MiB).
const MAX_ARTIFACT_BYTES: u64 = 32 * 1024 * 1024;

const INDEX_HTML: &str = include_str!("../assets/index.html");
const APP_CSS: &str = include_str!("../assets/app.css");
const APP_JS: &str = include_str!("../assets/app.js");
const FAVICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#131416"/><path d="M16 6L18.8 13.2L26 16L18.8 18.8L16 26L13.2 18.8L6 16L13.2 13.2L16 6Z" fill="#8ab4f8"/></svg>"##;

const CSP_HEADER: &str = "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

/// Base loopback URL for the local viewer.
pub fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// Viewer URL for a message, preserving a branch leaf when it differs from the message.
pub fn message_url(port: u16, message_id: Uuid, leaf_id: Option<Uuid>) -> String {
    match leaf_id.filter(|leaf| *leaf != message_id) {
        Some(leaf) => format!("http://127.0.0.1:{port}/messages/{message_id}?leaf={leaf}"),
        None => format!("http://127.0.0.1:{port}/messages/{message_id}"),
    }
}

/// Viewer URL for a session.
pub fn session_url(port: u16, session_id: Uuid) -> String {
    format!("http://127.0.0.1:{port}/sessions/{session_id}")
}

#[derive(Clone)]
struct ViewerState {
    client: Arc<RwLock<Client>>,
    port: u16,
}

impl ViewerState {
    async fn client(&self) -> Client {
        self.client.read().await.clone()
    }
}

/// A loopback viewer bound to `127.0.0.1` (and best-effort `[::1]` when a fixed port is used).
pub struct BoundViewer {
    v4: TcpListener,
    v6: Option<TcpListener>,
    addr: SocketAddr,
    client: Arc<RwLock<Client>>,
}

impl BoundViewer {
    /// Bind the loopback viewer on `127.0.0.1:port`. Passing `0` chooses an ephemeral port.
    pub async fn bind(port: u16, client: Client) -> Result<Self> {
        let v4 = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
            .await
            .with_context(|| format!("bind local viewer on 127.0.0.1:{port}"))?;
        let addr = v4.local_addr().context("read bound viewer address")?;
        // Best-effort IPv6 loopback on the same port so `http://localhost:<port>` works
        // on macOS/Linux hosts where `localhost` resolves to `::1` first.
        let v6 = TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, addr.port())))
            .await
            .ok();
        Ok(Self {
            v4,
            v6,
            addr,
            client: Arc::new(RwLock::new(client)),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn url(&self) -> String {
        base_url(self.addr.port())
    }

    /// Shared client handle so long-running callers (such as `sync --watch`) can refresh keys.
    pub fn client_handle(&self) -> Arc<RwLock<Client>> {
        Arc::clone(&self.client)
    }

    /// Serve until `shutdown` resolves.
    pub async fn serve<F>(self, shutdown: F) -> Result<()>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let app = router(self.client, self.addr.port());
        let (tx, rx) = tokio::sync::watch::channel(false);
        tokio::spawn(async move {
            shutdown.await;
            let _ = tx.send(true);
        });
        let wait = |mut rx: tokio::sync::watch::Receiver<bool>| async move {
            let _ = rx.wait_for(|done| *done).await;
        };
        if let Some(v6) = self.v6 {
            let app_v6 = app.clone();
            let rx_v6 = rx.clone();
            let (r4, r6) = tokio::join!(
                axum::serve(self.v4, app).with_graceful_shutdown(wait(rx)),
                axum::serve(v6, app_v6).with_graceful_shutdown(wait(rx_v6)),
            );
            r4.context("serve local viewer on 127.0.0.1")?;
            r6.context("serve local viewer on [::1]")?;
        } else {
            axum::serve(self.v4, app)
                .with_graceful_shutdown(wait(rx))
                .await
                .context("serve local viewer on 127.0.0.1")?;
        }
        Ok(())
    }
}

/// Build the read-only Axum router for the local viewer.
pub fn router(client: Arc<RwLock<Client>>, port: u16) -> Router {
    let state = ViewerState { client, port };
    let api = Router::new()
        .route("/status", get(api_status))
        .route("/sources", get(api_sources))
        .route("/sessions", get(api_sessions))
        .route("/sessions/{id}", get(api_session))
        .route("/sessions/{id}/messages", get(api_session_messages))
        .route("/sessions/{id}/summary", get(api_session_summary))
        .route("/docs", get(api_docs))
        .route("/docs/{slug}", get(api_doc))
        .route("/docs/{slug}/revisions", get(api_doc_revisions))
        .route("/docs/{slug}/revisions/{version}", get(api_doc_revision))
        .route("/reflection/runs", get(api_reflection_runs))
        .route("/messages/{id}", get(api_message))
        .route("/messages/{id}/around", get(api_message_around))
        .route("/messages/{id}/content", get(api_message_content))
        .route("/messages/{id}/view", get(api_message_view))
        .route("/search", get(api_search))
        .route("/artifacts/{id}/content", get(api_artifact_content))
        .route_layer(middleware::from_fn(require_same_origin_api));

    Router::new()
        .route("/", get(index_page))
        .route("/docs", get(index_page))
        .route("/docs/{slug}", get(index_page_doc))
        .route("/sessions/{id}", get(index_page_session))
        .route("/messages/{id}", get(index_page_message))
        .route("/v1/messages/{id}", get(redirect_v1_message))
        .route("/assets/app.css", get(asset_css))
        .route("/assets/app.js", get(asset_js))
        .route("/favicon.svg", get(asset_favicon))
        .nest("/api", api)
        .fallback(not_found_handler)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security_middleware,
        ))
        .with_state(state)
}

/// Enforce loopback `Host` header (blocks DNS rebinding), read-only methods, and strict response headers.
async fn security_middleware(
    State(state): State<ViewerState>,
    request: Request,
    next: Next,
) -> Response {
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        return json_error(
            StatusCode::METHOD_NOT_ALLOWED,
            "method_not_allowed",
            "The local viewer is read-only.",
        );
    }
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok());
    if !host.is_some_and(|h| is_allowed_host(h, state.port)) {
        return json_error(
            StatusCode::FORBIDDEN,
            "forbidden_host",
            "Host header must target loopback.",
        );
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP_HEADER),
    );
    response
}

fn is_allowed_host(host: &str, port: u16) -> bool {
    let trimmed = host.trim();
    if let Some((name, given_port)) = split_host_port(trimmed) {
        if given_port != port.to_string() {
            return false;
        }
        is_loopback_name(name)
    } else {
        // Allow portless Host headers only when bound on port 80 or in header-only tests.
        port == 80 && is_loopback_name(trimmed)
    }
}

fn split_host_port(host: &str) -> Option<(&str, &str)> {
    if let Some(rest) = host.strip_prefix('[') {
        let (addr, after) = rest.split_once(']')?;
        let port = after.strip_prefix(':')?;
        Some((addr, port))
    } else {
        host.rsplit_once(':')
    }
}

fn is_loopback_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("localhost") || name == "127.0.0.1" || name == "::1"
}

/// Block cross-site browser requests to `/api/*` endpoints.
async fn require_same_origin_api(request: Request, next: Next) -> Response {
    if let Some(site) = request
        .headers()
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        && !matches!(site, "same-origin" | "none")
    {
        return json_error(
            StatusCode::FORBIDDEN,
            "cross_site_forbidden",
            "Cross-site requests to the local viewer API are rejected.",
        );
    }
    next.run(request).await
}

async fn index_page() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn index_page_doc(Path(_slug): Path<String>) -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn index_page_session(Path(_id): Path<Uuid>) -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn index_page_message(Path(_id): Path<Uuid>) -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn redirect_v1_message(Path(id): Path<Uuid>) -> Redirect {
    Redirect::temporary(&format!("/messages/{id}"))
}

async fn asset_css() -> Response {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        [(header::CACHE_CONTROL, "no-store")],
        APP_CSS,
    )
        .into_response()
}

async fn asset_js() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        [(header::CACHE_CONTROL, "no-store")],
        APP_JS,
    )
        .into_response()
}

async fn asset_favicon() -> Response {
    ([(header::CONTENT_TYPE, "image/svg+xml")], FAVICON_SVG).into_response()
}

async fn not_found_handler() -> Response {
    json_error(StatusCode::NOT_FOUND, "not_found", "Resource not found.")
}

struct ViewerError {
    status: StatusCode,
    code: String,
    detail: String,
}

impl From<sessiondb_client::Error> for ViewerError {
    fn from(error: sessiondb_client::Error) -> Self {
        match error {
            sessiondb_client::Error::Problem(problem) => Self {
                status: StatusCode::from_u16(problem.status).unwrap_or(StatusCode::BAD_GATEWAY),
                code: problem.code,
                detail: problem.detail,
            },
            sessiondb_client::Error::Http(status) => Self {
                status,
                code: "upstream_http_error".into(),
                detail: format!("Upstream SessionDB server returned HTTP {status}."),
            },
            sessiondb_client::Error::Authentication(detail) => Self {
                status: StatusCode::UNAUTHORIZED,
                code: "authentication_error".into(),
                detail,
            },
            sessiondb_client::Error::Transport(err) => Self {
                status: StatusCode::BAD_GATEWAY,
                code: "upstream_unreachable".into(),
                detail: format!("Could not reach SessionDB server: {err}"),
            },
            other => Self {
                status: StatusCode::BAD_GATEWAY,
                code: "upstream_error".into(),
                detail: other.to_string(),
            },
        }
    }
}

impl IntoResponse for ViewerError {
    fn into_response(self) -> Response {
        json_error(self.status, &self.code, &self.detail)
    }
}

fn json_error(status: StatusCode, code: &str, detail: &str) -> Response {
    (
        status,
        Json(serde_json::json!({
            "error": {
                "status": status.as_u16(),
                "code": code,
                "detail": detail,
            }
        })),
    )
        .into_response()
}

type ApiResult<T> = std::result::Result<T, ViewerError>;

#[derive(Serialize)]
struct StatusPayload {
    server: String,
    viewer_url: String,
    info: ServerInfo,
}

async fn api_status(State(state): State<ViewerState>) -> ApiResult<Json<StatusPayload>> {
    let client = state.client().await;
    let info = client.info().await?;
    Ok(Json(StatusPayload {
        server: client.server().to_owned(),
        viewer_url: base_url(state.port),
        info,
    }))
}

async fn api_sources(State(state): State<ViewerState>) -> ApiResult<Json<Page<Source>>> {
    let client = state.client().await;
    let page = client
        .sources(&ListOptions {
            limit: Some(200),
            ..Default::default()
        })
        .await?;
    Ok(Json(page))
}

#[derive(Deserialize)]
struct SessionsQuery {
    limit: Option<u32>,
    cursor: Option<String>,
    harness: Option<Harness>,
    member: Option<String>,
    device_label: Option<String>,
    tag: Option<String>,
    after: Option<DateTime<Utc>>,
    before: Option<DateTime<Utc>>,
}

async fn api_sessions(
    State(state): State<ViewerState>,
    Query(query): Query<SessionsQuery>,
) -> ApiResult<Json<Page<Session>>> {
    let member = parse_optional_member(query.member.as_deref())?;
    let client = state.client().await;
    let page = client
        .sessions(&SessionFilter {
            limit: Some(query.limit.unwrap_or(40).clamp(1, 200)),
            cursor: query.cursor.filter(|s| !s.is_empty()),
            harness: query.harness,
            member,
            device_label: query.device_label.filter(|s| !s.is_empty()),
            tag: query.tag.filter(|s| !s.is_empty()),
            after: query.after,
            before: query.before,
            ..Default::default()
        })
        .await?;
    Ok(Json(page))
}

async fn api_session(
    State(state): State<ViewerState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Session>> {
    let client = state.client().await;
    Ok(Json(client.session(id).await?))
}

#[derive(Deserialize)]
struct SessionMessagesQuery {
    limit: Option<u32>,
    cursor: Option<String>,
    leaf_id: Option<Uuid>,
}

async fn api_session_messages(
    State(state): State<ViewerState>,
    Path(id): Path<Uuid>,
    Query(query): Query<SessionMessagesQuery>,
) -> ApiResult<Json<Page<Message>>> {
    let client = state.client().await;
    let page = client
        .messages(
            id,
            &MessageFilter {
                limit: Some(query.limit.unwrap_or(200).clamp(1, 200)),
                cursor: query.cursor.filter(|s| !s.is_empty()),
                leaf_id: query.leaf_id,
            },
        )
        .await?;
    Ok(Json(page))
}

async fn api_session_summary(
    State(state): State<ViewerState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SessionSummary>> {
    let client = state.client().await;
    Ok(Json(client.session_summary(id).await?))
}

#[derive(Deserialize)]
struct DocsQuery {
    q: Option<String>,
    kind: Option<DocumentKind>,
    limit: Option<u32>,
    cursor: Option<String>,
}

async fn api_docs(
    State(state): State<ViewerState>,
    Query(query): Query<DocsQuery>,
) -> ApiResult<Json<Page<DocumentSummary>>> {
    let client = state.client().await;
    let page = client
        .docs(&DocumentListOptions {
            limit: Some(query.limit.unwrap_or(100).clamp(1, 200)),
            cursor: query.cursor.filter(|s| !s.is_empty()),
            q: query.q.filter(|s| !s.trim().is_empty()),
            kind: query.kind,
        })
        .await?;
    Ok(Json(page))
}

async fn api_doc(
    State(state): State<ViewerState>,
    Path(slug): Path<String>,
) -> ApiResult<Json<Document>> {
    if !is_valid_document_slug(&slug) {
        return Err(ViewerError {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_slug".into(),
            detail: "Invalid document slug.".into(),
        });
    }
    let client = state.client().await;
    Ok(Json(client.doc(&slug).await?))
}

#[derive(Deserialize)]
struct RevisionsQuery {
    limit: Option<u32>,
    cursor: Option<String>,
}

async fn api_doc_revisions(
    State(state): State<ViewerState>,
    Path(slug): Path<String>,
    Query(query): Query<RevisionsQuery>,
) -> ApiResult<Json<Page<DocumentRevisionSummary>>> {
    if !is_valid_document_slug(&slug) {
        return Err(ViewerError {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_slug".into(),
            detail: "Invalid document slug.".into(),
        });
    }
    let client = state.client().await;
    let page = client
        .doc_revisions(
            &slug,
            &ListOptions {
                limit: Some(query.limit.unwrap_or(50).clamp(1, 200)),
                cursor: query.cursor.filter(|s| !s.is_empty()),
                harness: None,
            },
        )
        .await?;
    Ok(Json(page))
}

async fn api_doc_revision(
    State(state): State<ViewerState>,
    Path((slug, version)): Path<(String, u32)>,
) -> ApiResult<Json<DocumentRevision>> {
    if !is_valid_document_slug(&slug) || version == 0 {
        return Err(ViewerError {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_path".into(),
            detail: "Invalid document slug or version.".into(),
        });
    }
    let client = state.client().await;
    Ok(Json(client.doc_revision(&slug, version).await?))
}

async fn api_reflection_runs(
    State(state): State<ViewerState>,
    Query(query): Query<RevisionsQuery>,
) -> ApiResult<Json<Page<ReflectionRun>>> {
    let client = state.client().await;
    let page = client
        .reflection_runs(&ListOptions {
            limit: Some(query.limit.unwrap_or(10).clamp(1, 50)),
            cursor: query.cursor.filter(|s| !s.is_empty()),
            harness: None,
        })
        .await?;
    Ok(Json(page))
}

async fn api_message(
    State(state): State<ViewerState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Message>> {
    let client = state.client().await;
    Ok(Json(client.message(id).await?))
}

#[derive(Deserialize)]
struct AroundQuery {
    before: Option<u32>,
    after: Option<u32>,
    leaf_id: Option<Uuid>,
}

async fn api_message_around(
    State(state): State<ViewerState>,
    Path(id): Path<Uuid>,
    Query(query): Query<AroundQuery>,
) -> ApiResult<Json<MessageContext>> {
    let client = state.client().await;
    let context = client
        .read_around(
            id,
            &AroundOptions {
                before: query.before.map(|v| v.min(50)),
                after: query.after.map(|v| v.min(50)),
                leaf_id: query.leaf_id,
            },
        )
        .await?;
    Ok(Json(context))
}

async fn api_message_content(
    State(state): State<ViewerState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<FullContent>> {
    let client = state.client().await;
    Ok(Json(client.content(id).await?))
}

#[derive(Deserialize)]
struct MessageViewQuery {
    leaf: Option<Uuid>,
}

#[derive(Serialize)]
struct MessageViewPayload {
    session: Session,
    anchor: Message,
    anchor_full: Option<FullContent>,
    branch_choices: Vec<Uuid>,
    around_fallback: Option<MessageContext>,
}

async fn api_message_view(
    State(state): State<ViewerState>,
    Path(id): Path<Uuid>,
    Query(query): Query<MessageViewQuery>,
) -> ApiResult<Json<MessageViewPayload>> {
    let client = state.client().await;
    let anchor = client.message(id).await?;
    let session_fut = client.session(anchor.session_id);
    let around_fut = async {
        match client
            .read_around(
                id,
                &AroundOptions {
                    before: Some(25),
                    after: Some(25),
                    leaf_id: query.leaf,
                },
            )
            .await
        {
            Ok(ctx) => Ok(ctx),
            Err(sessiondb_client::Error::Problem(p))
                if query.leaf.is_some() && p.code == "invalid_branch" =>
            {
                client
                    .read_around(
                        id,
                        &AroundOptions {
                            before: Some(25),
                            after: Some(25),
                            leaf_id: None,
                        },
                    )
                    .await
            }
            Err(err) => Err(err),
        }
    };
    let full_fut = async {
        if anchor.truncated {
            client.content(id).await.ok()
        } else {
            None
        }
    };
    let (session, around, anchor_full) = tokio::join!(session_fut, around_fut, full_fut);
    let session = session?;
    let around = around.ok();
    let branch_choices = around
        .as_ref()
        .map(|ctx| ctx.branch_choices.clone())
        .unwrap_or_default();
    Ok(Json(MessageViewPayload {
        session,
        anchor,
        anchor_full,
        branch_choices,
        around_fallback: around,
    }))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
    mode: Option<SearchMode>,
    sort: Option<SearchSort>,
    member: Option<String>,
    device_label: Option<String>,
    harness: Option<Harness>,
    role: Option<Role>,
    include_tools: Option<bool>,
    limit: Option<u32>,
    cursor: Option<String>,
}

async fn api_search(
    State(state): State<ViewerState>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<SearchResponse>> {
    let q = query.q.trim().to_owned();
    if q.is_empty() {
        return Err(ViewerError {
            status: StatusCode::BAD_REQUEST,
            code: "empty_query".into(),
            detail: "Search query must not be empty.".into(),
        });
    }
    let member = parse_optional_member(query.member.as_deref())?;
    let client = state.client().await;
    let mut response = client
        .search(&SearchRequest {
            query: q,
            mode: query.mode.unwrap_or_default(),
            sort: query.sort.unwrap_or_default(),
            limit: Some(query.limit.unwrap_or(20).clamp(1, 50)),
            cursor: query.cursor.filter(|s| !s.is_empty()),
            filters: SearchFilters {
                member,
                device_label: query.device_label.filter(|s| !s.is_empty()),
                harnesses: query.harness.into_iter().collect(),
                roles: query.role.into_iter().collect(),
                include_tools: query.include_tools.unwrap_or(false),
                ..Default::default()
            },
        })
        .await?;
    for hit in &mut response.data {
        hit.url = message_url(state.port, hit.message_id, Some(hit.leaf_id));
    }
    Ok(Json(response))
}

async fn api_artifact_content(
    State(state): State<ViewerState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let client = state.client().await;
    let meta = client.artifact(id).await?;
    if meta.byte_length > MAX_ARTIFACT_BYTES {
        return Err(ViewerError {
            status: StatusCode::PAYLOAD_TOO_LARGE,
            code: "artifact_too_large".into(),
            detail: "Artifact exceeds the local viewer inline size limit.".into(),
        });
    }
    let mut bytes = Vec::with_capacity(meta.byte_length.min(1024 * 1024) as usize);
    client.artifact_to(id, &mut bytes).await?;
    // Only render safe raster image types inline; force download for everything else (incl. SVG/HTML).
    let (content_type, disposition) = match meta.media_type.as_str() {
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" => {
            (meta.media_type.as_str(), "inline")
        }
        _ => ("application/octet-stream", "attachment"),
    };
    let mut response = bytes.into_response();
    if let Ok(value) = HeaderValue::from_str(content_type) {
        response.headers_mut().insert(header::CONTENT_TYPE, value);
    }
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static(disposition),
    );
    Ok(response)
}

fn parse_optional_member(raw: Option<&str>) -> ApiResult<Option<MemberHandle>> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    raw.parse::<MemberHandle>()
        .map(Some)
        .map_err(|detail| ViewerError {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_member".into(),
            detail: detail.to_owned(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::post;
    use std::time::Duration;

    async fn start_mock_upstream() -> (SocketAddr, Uuid, Uuid, Uuid, Uuid) {
        let session_id = Uuid::new_v4();
        let message_id = Uuid::new_v4();
        let png_artifact_id = Uuid::new_v4();
        let svg_artifact_id = Uuid::new_v4();
        let sid = session_id;
        let mid = message_id;
        let png_id = png_artifact_id;
        let svg_id = svg_artifact_id;
        let upstream = Router::new()
            .route(
                "/v1/info",
                get(|| async {
                    Json(serde_json::json!({
                        "api_version": "v1",
                        "server_version": "0.1.0-test",
                        "capabilities": ["searchMessages"],
                        "limits": { "max_file_bytes": 1048576 }
                    }))
                }),
            )
            .route(
                "/v1/messages/{id}",
                get(move |Path(id): Path<Uuid>| async move {
                    if id != mid {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    Json(serde_json::json!({
                        "id": mid,
                        "session_id": sid,
                        "role": "assistant",
                        "native_role": "assistant",
                        "origin": "model",
                        "sequence": 1,
                        "timestamp": "2026-12-21T12:00:00Z",
                        "conversation_parent_id": null,
                        "content": [{ "type": "text", "text": "<script>alert(1)</script> Hello **world**" }],
                        "truncated": true,
                        "content_url": format!("http://upstream.example/v1/messages/{mid}/content")
                    }))
                    .into_response()
                }),
            )
            .route(
                "/v1/messages/{id}/content",
                get(move |Path(id): Path<Uuid>| async move {
                    if id != mid {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    Json(serde_json::json!({
                        "message_id": mid,
                        "content": [{ "type": "text", "text": "Full untruncated message body" }]
                    }))
                    .into_response()
                }),
            )
            .route(
                "/v1/messages/{id}/around",
                get(move |Path(id): Path<Uuid>| async move {
                    if id != mid {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    Json(serde_json::json!({
                        "anchor_id": mid,
                        "branch_choices": [],
                        "data": []
                    }))
                    .into_response()
                }),
            )
            .route(
                "/v1/sessions/{id}",
                get(move |Path(id): Path<Uuid>| async move {
                    if id != sid {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    Json(serde_json::json!({
                        "id": sid,
                        "source_id": null,
                        "device_label": "test-box",
                        "member": "ada",
                        "harness": "codex",
                        "native_session_id": "native-1",
                        "title": "Test session",
                        "tags": [],
                        "project_ids": [],
                        "recorded_cwd": "/work/app",
                        "started_at": "2026-12-21T12:00:00Z",
                        "updated_at": "2026-12-21T12:01:00Z",
                        "message_count": 1,
                        "relations": []
                    }))
                    .into_response()
                }),
            )
            .route(
                "/v1/artifacts/{id}",
                get(move |Path(id): Path<Uuid>| async move {
                    let (media, len) = if id == png_id {
                        ("image/png", 4)
                    } else if id == svg_id {
                        ("image/svg+xml", 25)
                    } else {
                        return StatusCode::NOT_FOUND.into_response();
                    };
                    Json(serde_json::json!({
                        "id": id,
                        "session_id": sid,
                        "media_type": media,
                        "kind": "image",
                        "byte_length": len,
                        "content_url": format!("http://upstream.example/v1/artifacts/{id}/content")
                    }))
                    .into_response()
                }),
            )
            .route(
                "/v1/artifacts/{id}/content",
                get(move |Path(id): Path<Uuid>| async move {
                    if id == png_id {
                        b"\x89PNG".to_vec().into_response()
                    } else if id == svg_id {
                        b"<svg onload=alert(1)/>".to_vec().into_response()
                    } else {
                        StatusCode::NOT_FOUND.into_response()
                    }
                }),
            )
            .route(
                "/v1/docs",
                get(|| async {
                    Json(serde_json::json!({
                        "data": [{
                            "id": Uuid::nil(),
                            "slug": "review-queues",
                            "title": "Review Queues",
                            "scope": "Moderation workflows and queue rules.",
                            "kind": "domain",
                            "version": 2,
                            "session_count": 4,
                            "links_to": ["browser-automation"],
                            "referenced_by": ["campaign-reporting"],
                            "created_at": "2026-12-20T00:00:00Z",
                            "updated_at": "2026-12-21T12:00:00Z"
                        }],
                        "next_cursor": null
                    }))
                }),
            )
            .route(
                "/v1/docs/{slug}",
                get(move |Path(slug): Path<String>| async move {
                    if slug != "review-queues" {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    Json(serde_json::json!({
                        "id": Uuid::nil(),
                        "slug": "review-queues",
                        "title": "Review Queues",
                        "scope": "Moderation workflows and queue rules.",
                        "kind": "domain",
                        "body_md": format!("# Review Queues\n\nSee [[browser-automation]] ([msg](/messages/{mid})).\n"),
                        "version": 2,
                        "session_count": 4,
                        "source_session_ids": [sid],
                        "links_to": [{ "slug": "browser-automation", "title": "Browser Automation", "kind": "cross_cutting" }],
                        "referenced_by": [{ "slug": "campaign-reporting", "title": "Campaign Reporting", "kind": "domain" }],
                        "created_at": "2026-12-20T00:00:00Z",
                        "updated_at": "2026-12-21T12:00:00Z"
                    }))
                    .into_response()
                }),
            )
            .route(
                "/v1/docs/{slug}/revisions",
                get(|Path(slug): Path<String>| async move {
                    if slug != "review-queues" {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    Json(serde_json::json!({
                        "data": [{
                            "id": Uuid::nil(),
                            "document_id": Uuid::nil(),
                            "version": 2,
                            "title": "Review Queues",
                            "scope": "Moderation workflows and queue rules.",
                            "change_note": "Weekly re-synthesis",
                            "trigger_kind": "slow",
                            "source_session_ids": [],
                            "created_at": "2026-12-21T12:00:00Z"
                        }],
                        "next_cursor": null
                    }))
                    .into_response()
                }),
            )
            .route(
                "/v1/reflection/runs",
                get(|| async {
                    Json(serde_json::json!({
                        "data": [{
                            "id": Uuid::nil(),
                            "profile_id": null,
                            "mode": "fast",
                            "status": "completed",
                            "sessions_processed": 3,
                            "documents_created": 0,
                            "documents_updated": 1,
                            "summary": "Updated review-queues.",
                            "error": null,
                            "started_at": "2026-12-21T11:59:00Z",
                            "finished_at": "2026-12-21T12:00:00Z"
                        }],
                        "next_cursor": null
                    }))
                }),
            )
            .route(
                "/v1/search",
                post(move || async move {
                    Json(serde_json::json!({
                        "data": [{
                            "session_id": sid,
                            "source_id": null,
                            "member": "ada",
                            "device_label": "test-box",
                            "recorded_cwd": "/work/app",
                            "message_id": mid,
                            "leaf_id": mid,
                            "block_index": 0,
                            "block_type": "text",
                            "project_ids": [],
                            "title": "Test session",
                            "harness": "codex",
                            "role": "assistant",
                            "origin": "model",
                            "timestamp": "2026-12-21T12:00:00Z",
                            "excerpt": "Hello world",
                            "retrieved_by": ["keyword"],
                            "url": format!("http://upstream.example/v1/messages/{mid}"),
                            "show_command": format!("sessiondb messages show {mid} -C 2")
                        }],
                        "next_cursor": null,
                        "mode": "keyword",
                        "coverage": {
                            "keyword_ready_messages": 1,
                            "embedding_eligible_passages": 0,
                            "embedded_passages": 0,
                            "embedding_profile_id": null
                        }
                    }))
                }),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, upstream).await;
        });
        (
            addr,
            session_id,
            message_id,
            png_artifact_id,
            svg_artifact_id,
        )
    }

    #[test]
    fn url_helpers_format_loopback_paths() {
        let mid = Uuid::new_v4();
        let leaf = Uuid::new_v4();
        assert_eq!(
            message_url(6768, mid, None),
            format!("http://127.0.0.1:6768/messages/{mid}")
        );
        assert_eq!(
            message_url(6768, mid, Some(mid)),
            format!("http://127.0.0.1:6768/messages/{mid}")
        );
        assert_eq!(
            message_url(6768, mid, Some(leaf)),
            format!("http://127.0.0.1:6768/messages/{mid}?leaf={leaf}")
        );
    }

    #[test]
    fn host_validation_blocks_dns_rebinding() {
        assert!(is_allowed_host("127.0.0.1:6768", 6768));
        assert!(is_allowed_host("localhost:6768", 6768));
        assert!(is_allowed_host("LOCALHOST:6768", 6768));
        assert!(is_allowed_host("[::1]:6768", 6768));
        assert!(!is_allowed_host("evil.example:6768", 6768));
        assert!(!is_allowed_host("127.0.0.1.evil.example:6768", 6768));
        assert!(!is_allowed_host("127.0.0.1:9999", 6768));
        assert!(!is_allowed_host("athena:6767", 6768));
    }

    #[tokio::test]
    async fn viewer_serves_html_proxies_api_and_enforces_loopback_guards() {
        let (upstream_addr, session_id, message_id, png_id, svg_id) = start_mock_upstream().await;
        let client = Client::new(
            &format!("http://{upstream_addr}"),
            "test-secret".into(),
            Duration::from_secs(5),
        )
        .unwrap();
        let bound = BoundViewer::bind(0, client).await.unwrap();
        let port = bound.port();
        let base = bound.url();
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        let server_task = tokio::spawn(async move {
            bound
                .serve(async move {
                    let _ = stop_rx.await;
                })
                .await
                .unwrap();
        });

        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();

        // 1. HTML shell + strict security headers
        let res = http
            .get(format!("{base}/messages/{message_id}"))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get("x-frame-options")
                .and_then(|v| v.to_str().ok()),
            Some("DENY")
        );
        assert_eq!(
            res.headers()
                .get("content-security-policy")
                .and_then(|v| v.to_str().ok()),
            Some(CSP_HEADER)
        );
        assert!(res.headers().get("access-control-allow-origin").is_none());
        let html = res.text().await.unwrap();
        assert!(html.contains("SessionDB"));

        // Static assets return proper content types
        let css = http
            .get(format!("{base}/assets/app.css"))
            .send()
            .await
            .unwrap();
        assert_eq!(css.status(), StatusCode::OK);
        assert!(
            css.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.starts_with("text/css"))
        );
        let js = http
            .get(format!("{base}/assets/app.js"))
            .send()
            .await
            .unwrap();
        assert_eq!(js.status(), StatusCode::OK);
        assert!(
            js.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.starts_with("application/javascript"))
        );

        // 2. Host header DNS rebinding rejected
        let bad_host = http
            .get(format!("{base}/api/status"))
            .header(header::HOST, format!("evil.example:{port}"))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_host.status(), StatusCode::FORBIDDEN);

        // 3. Cross-site Sec-Fetch-Site rejected on /api/*
        let cross_site = http
            .get(format!("{base}/api/status"))
            .header("sec-fetch-site", "cross-site")
            .send()
            .await
            .unwrap();
        assert_eq!(cross_site.status(), StatusCode::FORBIDDEN);

        // 4. Write method rejected
        let write_attempt = http
            .post(format!("{base}/api/status"))
            .send()
            .await
            .unwrap();
        assert_eq!(write_attempt.status(), StatusCode::METHOD_NOT_ALLOWED);

        // 5. Composite message view auto-expands truncated anchor + search URL rewrite
        let view: serde_json::Value = http
            .get(format!("{base}/api/messages/{message_id}/view"))
            .header("sec-fetch-site", "same-origin")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(view["session"]["id"], session_id.to_string());
        assert_eq!(view["anchor"]["id"], message_id.to_string());
        assert_eq!(
            view["anchor_full"]["content"][0]["text"],
            "Full untruncated message body"
        );

        let search: serde_json::Value = http
            .get(format!("{base}/api/search?q=hello"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            search["data"][0]["url"],
            format!("http://127.0.0.1:{port}/messages/{message_id}")
        );

        // 6. Artifacts: safe raster images render inline, SVG forced to octet-stream attachment
        let png = http
            .get(format!("{base}/api/artifacts/{png_id}/content"))
            .send()
            .await
            .unwrap();
        assert_eq!(png.status(), StatusCode::OK);
        assert_eq!(
            png.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
        assert_eq!(
            png.headers()
                .get(header::CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok()),
            Some("inline")
        );

        let svg = http
            .get(format!("{base}/api/artifacts/{svg_id}/content"))
            .send()
            .await
            .unwrap();
        assert_eq!(svg.status(), StatusCode::OK);
        assert_eq!(
            svg.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("application/octet-stream")
        );
        assert_eq!(
            svg.headers()
                .get(header::CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok()),
            Some("attachment")
        );

        // 7. Legacy /v1/messages/<id> redirects to /messages/<id>
        let legacy = http
            .get(format!("{base}/v1/messages/{message_id}"))
            .send()
            .await
            .unwrap();
        assert_eq!(legacy.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            legacy
                .headers()
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok()),
            Some(format!("/messages/{message_id}").as_str())
        );

        // 8. Topical docs HTML routes and read-only JSON proxy
        let docs_html = http.get(format!("{base}/docs")).send().await.unwrap();
        assert_eq!(docs_html.status(), StatusCode::OK);
        let doc_html = http
            .get(format!("{base}/docs/review-queues"))
            .send()
            .await
            .unwrap();
        assert_eq!(doc_html.status(), StatusCode::OK);

        let docs_list: serde_json::Value = http
            .get(format!("{base}/api/docs"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(docs_list["data"][0]["slug"], "review-queues");

        let doc_detail: serde_json::Value = http
            .get(format!("{base}/api/docs/review-queues"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(doc_detail["links_to"][0]["slug"], "browser-automation");
        assert_eq!(doc_detail["referenced_by"][0]["slug"], "campaign-reporting");

        let doc_revs: serde_json::Value = http
            .get(format!("{base}/api/docs/review-queues/revisions"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(doc_revs["data"][0]["trigger_kind"], "slow");

        let bad_slug = http
            .get(format!("{base}/api/docs/Invalid_Slug"))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_slug.status(), StatusCode::BAD_REQUEST);

        let _ = stop_tx.send(());
        server_task.await.unwrap();
    }
}
