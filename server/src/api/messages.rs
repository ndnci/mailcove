//! Messages: listing/search, details, HTML preview, attachments, flags, deletion, sharing,
//! comparison, and mbox/eml import/export.

use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::{disposition, message_with_role, project_with_role};
use crate::auth::{Auth, ClientIp};
use crate::authz::ProjectRole;
use crate::error::{ApiError, ApiResult};
use crate::events::{Event, EventKind};
use crate::ingest::{self, Envelope};
use crate::mail::compare::{self, Side};
use crate::mail::search::{parse_date, Filter};
use crate::mail::{mbox, parse};
use crate::state::AppState;
use crate::store::messages::{self, ListQuery};
use crate::store::{audit, folders, inboxes, shares};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/projects/{project}/messages", get(list).delete(delete_many))
        .route("/projects/{project}/messages/read", post(mark_all_read))
        .route("/projects/{project}/folders", get(list_folders))
        .route("/projects/{project}/import", post(import))
        .route("/projects/{project}/export", get(export))
        .route("/messages/{id}", get(get_one).patch(update).delete(remove))
        .route("/messages/{id}/raw", get(raw))
        .route("/messages/{id}/html", get(html))
        .route("/messages/{id}/attachments/{index}", get(attachment))
        .route("/messages/{id}/cid/{cid}", get(cid))
        .route("/messages/{id}/shares", get(list_shares).post(create_share))
        .route("/messages/{id}/shares/{share}", delete(revoke_share))
        .route("/compare", get(compare_messages))
}

/// Query parameters shared by listing, deletion, export and the automation endpoints.
#[derive(Debug, Default, Deserialize)]
pub struct MessageParams {
    /// Search query (see the search syntax documentation).
    pub q: Option<String>,
    pub inbox: Option<String>,
    /// IMAP folder to list; `INBOX` (the captured mail) by default.
    pub folder: Option<String>,
    pub to: Option<String>,
    pub from: Option<String>,
    pub subject: Option<String>,
    /// Searches the body.
    pub contains: Option<String>,
    pub tag: Option<String>,
    /// RFC 3339 timestamp, `YYYY-MM-DD` or relative duration (`5m`).
    pub since: Option<String>,
    pub before: Option<String>,
    pub unread: Option<bool>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
    /// `asc` for oldest first.
    pub order: Option<String>,
}

pub async fn build_query(state: &AppState, project_id: &str, p: &MessageParams) -> ApiResult<ListQuery> {
    let mut filter = Filter::parse(p.q.as_deref().unwrap_or_default());
    let extra = Filter {
        to: p.to.iter().cloned().collect(),
        from: p.from.iter().cloned().collect(),
        subject: p.subject.iter().cloned().collect(),
        body: p.contains.iter().cloned().collect(),
        tags: p.tag.iter().cloned().collect(),
        inbox: p.inbox.clone(),
        is_read: p.unread.map(|u| !u),
        after: match &p.since {
            Some(s) => Some(parse_date(s, false).ok_or_else(|| ApiError::validation("invalid `since` value"))?),
            None => None,
        },
        before: match &p.before {
            Some(s) => Some(parse_date(s, true).ok_or_else(|| ApiError::validation("invalid `before` value"))?),
            None => None,
        },
        ..Default::default()
    };
    filter.merge(extra);
    let inbox_id = match &filter.inbox {
        Some(slug) => Some(inboxes::get(&state.db, project_id, slug).await?.id),
        None => None,
    };
    Ok(ListQuery {
        project_id: project_id.to_string(),
        inbox_id,
        folder: p.folder.as_deref().map(folders::canonical),
        filter,
        since_ms: None,
        limit: p.limit.unwrap_or(50),
        cursor: p.cursor.clone(),
        oldest_first: p.order.as_deref() == Some("asc"),
    })
}

async fn list(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path(project): Path<String>,
    Query(params): Query<MessageParams>,
) -> ApiResult<Json<messages::Page>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    let query = build_query(&state, &project.id, &params).await?;
    Ok(Json(messages::list(&state.db, &query).await?))
}

/// IMAP folders holding messages, with their counts. `INBOX` (the captured mail) comes first;
/// the others only exist once an IMAP client stored something in them.
async fn list_folders(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path(project): Path<String>,
    Query(params): Query<MessageParams>,
) -> ApiResult<Json<Vec<folders::FolderInfo>>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    let inbox_id = match &params.inbox {
        Some(slug) => Some(inboxes::get(&state.db, &project.id, slug).await?.id),
        None => None,
    };
    Ok(Json(folders::with_counts(&state.db, &project.id, inbox_id.as_deref()).await?))
}

/// Deletes all messages matching the filters (all messages when no filter is given).
async fn delete_many(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path(project): Path<String>,
    Query(params): Query<MessageParams>,
) -> ApiResult<Json<serde_json::Value>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Member).await?;
    let query = build_query(&state, &project.id, &params).await?;
    let deleted = messages::delete_matching(&state.db, &query).await?;
    audit::record(&state.db, &p.actor(), "messages.deleted", &format!("{deleted} messages"), Some(&project.id), &ip.to_string()).await;
    state.events.publish(Event {
        kind: EventKind::MessagesCleared,
        project_id: project.id,
        inbox_id: query.inbox_id,
        message_id: None,
        data: None,
    });
    Ok(Json(json!({ "deleted": deleted })))
}

async fn mark_all_read(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path(project): Path<String>,
    Query(params): Query<MessageParams>,
) -> ApiResult<Json<serde_json::Value>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Member).await?;
    let inbox_id = match &params.inbox {
        Some(slug) => Some(inboxes::get(&state.db, &project.id, slug).await?.id),
        None => None,
    };
    let folder = params.folder.as_deref().map(folders::canonical).unwrap_or_else(|| messages::INBOX.to_string());
    let updated = messages::mark_all_read(&state.db, &project.id, inbox_id.as_deref(), &folder).await?;
    state.events.publish(Event { kind: EventKind::MessagesCleared, project_id: project.id, inbox_id, message_id: None, data: None });
    Ok(Json(json!({ "updated": updated })))
}

async fn get_one(State(state): State<AppState>, Auth(p): Auth, Path(id): Path<String>) -> ApiResult<Json<messages::Detail>> {
    message_with_role(&state, &p, &id, ProjectRole::Viewer).await?;
    Ok(Json(messages::load_detail(&state.db, &id, &state.public_url).await?))
}

async fn update(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path(id): Path<String>,
    Json(patch): Json<messages::Patch>,
) -> ApiResult<Json<messages::Summary>> {
    let row = message_with_role(&state, &p, &id, ProjectRole::Member).await?;
    messages::update(&state.db, &id, &patch).await?;
    let summary = messages::get_summary(&state.db, &id).await?;
    state.events.publish(Event {
        kind: EventKind::MessageUpdated,
        project_id: row.project_id,
        inbox_id: Some(row.inbox_id),
        message_id: Some(id),
        data: Some(serde_json::to_value(&summary)?),
    });
    Ok(Json(summary))
}

async fn remove(State(state): State<AppState>, Auth(p): Auth, Path(id): Path<String>) -> ApiResult<StatusCode> {
    let row = message_with_role(&state, &p, &id, ProjectRole::Member).await?;
    messages::delete(&state.db, &id).await?;
    state.events.publish(Event {
        kind: EventKind::MessageDeleted,
        project_id: row.project_id,
        inbox_id: Some(row.inbox_id),
        message_id: Some(id),
        data: None,
    });
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct RawQuery {
    download: Option<bool>,
}

async fn raw(State(state): State<AppState>, Auth(p): Auth, Path(id): Path<String>, Query(q): Query<RawQuery>) -> ApiResult<Response> {
    let row = message_with_role(&state, &p, &id, ProjectRole::Viewer).await?;
    let raw = messages::raw(&state.db, &id).await?;
    Ok(raw_response(raw, &row.subject, q.download.unwrap_or(false)))
}

pub fn raw_response(raw: Vec<u8>, subject: &str, download: bool) -> Response {
    let name = format!("{}.eml", if subject.trim().is_empty() { "message" } else { subject.trim() });
    let mut headers = HeaderMap::new();
    if download {
        headers.insert(header::CONTENT_TYPE, "message/rfc822".parse().expect("static header"));
        headers.insert(
            header::CONTENT_DISPOSITION,
            disposition("attachment", &name).parse().unwrap_or_else(|_| "attachment".parse().expect("static header")),
        );
    } else {
        headers.insert(header::CONTENT_TYPE, "text/plain; charset=utf-8".parse().expect("static header"));
    }
    (headers, raw).into_response()
}

#[derive(Deserialize)]
pub struct HtmlQuery {
    /// `false` blocks remote images and fonts.
    pub remote: Option<bool>,
}

async fn html(State(state): State<AppState>, Auth(p): Auth, Path(id): Path<String>, Query(q): Query<HtmlQuery>) -> ApiResult<Response> {
    message_with_role(&state, &p, &id, ProjectRole::Viewer).await?;
    let raw = messages::raw(&state.db, &id).await?;
    Ok(html_response(&raw, &format!("/api/v1/messages/{id}"), q.remote.unwrap_or(true)))
}

/// Serves message HTML for a sandboxed iframe: no scripts, opaque origin, `cid:` rewritten.
pub fn html_response(raw: &[u8], base: &str, remote: bool) -> Response {
    let parsed = parse::details(raw);
    let html = match (&parsed.html, &parsed.text) {
        (Some(h), _) => h.clone(),
        (None, Some(t)) => format!("<pre style=\"white-space:pre-wrap;font-family:ui-monospace,monospace\">{}</pre>", escape_html(t)),
        _ => String::new(),
    };
    let html = rewrite_cid(&html, base);
    let page = format!("<!doctype html><meta charset=\"utf-8\"><base target=\"_blank\">{html}");
    let sources = if remote { "data: blob: https: http:" } else { "data: blob:" };
    let csp = format!(
        "default-src 'none'; img-src 'self' {sources}; style-src 'unsafe-inline' {sources}; font-src {sources}; media-src {sources}; \
         frame-ancestors 'self'; form-action 'none'; sandbox allow-popups allow-popups-to-escape-sandbox"
    );
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, "text/html; charset=utf-8".parse().expect("static header"));
    headers.insert(header::CONTENT_SECURITY_POLICY, csp.parse().expect("valid CSP"));
    headers.insert(header::CACHE_CONTROL, "private, max-age=300".parse().expect("static header"));
    (headers, page).into_response()
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn rewrite_cid(html: &str, base: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(pos) = rest.to_ascii_lowercase().find("cid:") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 4..];
        let end = after.find(['"', '\'', ')', ' ', '>']).unwrap_or(after.len());
        let cid = &after[..end];
        let encoded: String = cid
            .bytes()
            .map(|b| if b.is_ascii_alphanumeric() || b"._-@".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect();
        out.push_str(&format!("{base}/cid/{encoded}"));
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

#[derive(Deserialize)]
pub struct AttachmentQuery {
    /// Display inline (images and PDF only) instead of downloading.
    pub inline: Option<bool>,
}

async fn attachment(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path((id, index)): Path<(String, u32)>,
    Query(q): Query<AttachmentQuery>,
) -> ApiResult<Response> {
    message_with_role(&state, &p, &id, ProjectRole::Viewer).await?;
    let raw = messages::raw(&state.db, &id).await?;
    attachment_response(&raw, index, q.inline.unwrap_or(false))
}

pub fn attachment_response(raw: &[u8], index: u32, inline: bool) -> ApiResult<Response> {
    let (name, content_type, bytes) = parse::attachment(raw, index).ok_or_else(|| ApiError::not_found("attachment"))?;
    let previewable = content_type.starts_with("image/") && content_type != "image/svg+xml" || content_type == "application/pdf";
    let kind = if inline && previewable { "inline" } else { "attachment" };
    let served_type = if kind == "inline" { content_type } else { "application/octet-stream".to_string() };
    let mut headers = HeaderMap::new();
    headers
        .insert(header::CONTENT_TYPE, served_type.parse().unwrap_or_else(|_| "application/octet-stream".parse().expect("static header")));
    headers.insert(
        header::CONTENT_DISPOSITION,
        disposition(kind, &name).parse().unwrap_or_else(|_| "attachment".parse().expect("static header")),
    );
    headers.insert(header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".parse().expect("static header"));
    Ok((headers, Body::from(bytes)).into_response())
}

async fn cid(State(state): State<AppState>, Auth(p): Auth, Path((id, cid)): Path<(String, String)>) -> ApiResult<Response> {
    message_with_role(&state, &p, &id, ProjectRole::Viewer).await?;
    let raw = messages::raw(&state.db, &id).await?;
    cid_response(&raw, &cid)
}

pub fn cid_response(raw: &[u8], cid: &str) -> ApiResult<Response> {
    let (content_type, bytes) = parse::part_by_cid(raw, cid).ok_or_else(|| ApiError::not_found("inline part"))?;
    let safe_type = if content_type.starts_with("image/") && content_type != "image/svg+xml" {
        content_type
    } else {
        "application/octet-stream".into()
    };
    Ok(([(header::CONTENT_TYPE, safe_type), (header::CACHE_CONTROL, "private, max-age=3600".into())], Body::from(bytes)).into_response())
}

async fn list_shares(State(state): State<AppState>, Auth(p): Auth, Path(id): Path<String>) -> ApiResult<Json<Vec<shares::Share>>> {
    message_with_role(&state, &p, &id, ProjectRole::Member).await?;
    Ok(Json(shares::list_for_message(&state.db, &id).await?))
}

#[derive(Deserialize)]
struct ShareInput {
    #[serde(default = "day")]
    expires_in_hours: i64,
}

fn day() -> i64 {
    24
}

async fn create_share(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path(id): Path<String>,
    Json(input): Json<ShareInput>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let row = message_with_role(&state, &p, &id, ProjectRole::Member).await?;
    let (share, token) = shares::create(&state.db, &id, &p.actor(), input.expires_in_hours).await?;
    audit::record(&state.db, &p.actor(), "message.shared", &id, Some(&row.project_id), &ip.to_string()).await;
    let url = format!("{}/share/{token}", state.public_url);
    Ok((StatusCode::CREATED, Json(json!({ "share": share, "url": url }))))
}

async fn revoke_share(State(state): State<AppState>, Auth(p): Auth, Path((id, share)): Path<(String, String)>) -> ApiResult<StatusCode> {
    message_with_role(&state, &p, &id, ProjectRole::Member).await?;
    shares::revoke(&state.db, &id, &share).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct CompareQuery {
    a: String,
    b: String,
}

async fn compare_messages(
    State(state): State<AppState>,
    Auth(p): Auth,
    Query(q): Query<CompareQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let left = message_with_role(&state, &p, &q.a, ProjectRole::Viewer).await?;
    let right = message_with_role(&state, &p, &q.b, ProjectRole::Viewer).await?;
    let left_parsed = parse::details(&messages::raw(&state.db, &q.a).await?);
    let right_parsed = parse::details(&messages::raw(&state.db, &q.b).await?);
    let addresses = |s: &str| {
        serde_json::from_str::<Vec<parse::EmailAddress>>(s)
            .unwrap_or_default()
            .iter()
            .map(|a| a.address.clone())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (lto, rto) = (addresses(&left.to_addrs), addresses(&right.to_addrs));
    let result = compare::compare(
        Side { subject: &left.subject, from: &left.from_addr, to: &lto, parsed: &left_parsed },
        Side { subject: &right.subject, from: &right.from_addr, to: &rto, parsed: &right_parsed },
    );
    Ok(Json(json!({
        "left": messages::Summary::from(left),
        "right": messages::Summary::from(right),
        "result": result,
    })))
}

#[derive(Deserialize)]
struct ImportQuery {
    inbox: Option<String>,
}

/// Imports a `.eml` (`message/rfc822`) or an mbox file (`application/mbox`).
async fn import(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path(project): Path<String>,
    Query(q): Query<ImportQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<serde_json::Value>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Member).await?;
    let inbox = match &q.inbox {
        Some(slug) => inboxes::get(&state.db, &project.id, slug).await?,
        None => inboxes::default_for(&state.db, &project.id).await?,
    };
    let content_type = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let is_mbox = content_type.contains("mbox") || body.starts_with(b"From ");
    let items = if is_mbox { mbox::split(&body) } else { vec![body.to_vec()] };
    if items.is_empty() {
        return Err(ApiError::validation("no message found in the upload"));
    }
    let mut imported = 0;
    for raw in items {
        let idx = parse::index(&raw);
        let env = Envelope {
            from: idx.from.as_ref().map(|f| f.address.clone()).unwrap_or_default(),
            to: idx.to.iter().map(|a| a.address.clone()).collect(),
            remote_addr: "import".into(),
            auth_inbox: Some(inbox.clone()),
            smtp_username: None,
        };
        ingest::store(&state, &inbox, &env, &raw, &idx).await?;
        imported += 1;
    }
    audit::record(&state.db, &p.actor(), "messages.imported", &format!("{imported} messages"), Some(&project.id), &ip.to_string()).await;
    Ok(Json(json!({ "imported": imported })))
}

/// Exports matching messages as an mbox file.
async fn export(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path(project): Path<String>,
    Query(params): Query<MessageParams>,
) -> ApiResult<Response> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    let mut query = build_query(&state, &project.id, &params).await?;
    query.limit = 500;
    query.oldest_first = true;
    let mut out = Vec::new();
    let mut count = 0usize;
    loop {
        let page = messages::list(&state.db, &query).await?;
        for m in &page.items {
            let raw = messages::raw(&state.db, &m.id).await?;
            let received = chrono::DateTime::parse_from_rfc3339(&m.received_at).map(|d| d.timestamp_millis()).unwrap_or_default();
            mbox::write_message(&mut out, &m.envelope_from, received, &raw);
            count += 1;
        }
        match page.next_cursor {
            Some(c) if count < 100_000 => query.cursor = Some(c),
            _ => break,
        }
    }
    let name = format!("{}-{}.mbox", project.slug, chrono::Utc::now().format("%Y%m%d-%H%M%S"));
    Ok(([(header::CONTENT_TYPE, "application/mbox".to_string()), (header::CONTENT_DISPOSITION, disposition("attachment", &name))], out)
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::rewrite_cid;

    #[test]
    fn cid_rewrite() {
        assert_eq!(rewrite_cid(r#"<img src="cid:logo@x">"#, "/b"), r#"<img src="/b/cid/logo@x">"#);
        assert_eq!(rewrite_cid("no refs", "/b"), "no refs");
    }
}
