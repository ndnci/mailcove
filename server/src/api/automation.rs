//! Endpoints built for automated tests and CI: wait for messages (long polling), fetch the
//! latest match with links/codes extracted, and assertions that fail with a non-2xx status.

use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::messages::{build_query, MessageParams};
use super::project_with_role;
use crate::auth::Auth;
use crate::authz::ProjectRole;
use crate::error::{ApiError, ApiResult};
use crate::events::EventKind;
use crate::mail::search::parse_duration_ms;
use crate::state::AppState;
use crate::store::messages::{self, Detail, ListQuery};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/projects/{project}/messages/wait", get(wait))
        .route("/projects/{project}/messages/latest", get(latest))
        .route("/projects/{project}/assert", post(assert))
}

const MAX_WAIT_MS: i64 = 300_000;

#[derive(Debug, Default, Deserialize)]
struct WaitParams {
    /// Number of matching messages to wait for (default 1).
    count: Option<i64>,
    /// How long to wait: `30s`, `2m`… (default 30s, max 5m).
    timeout: Option<String>,
}

fn timeout_ms(value: Option<&str>) -> ApiResult<i64> {
    match value {
        None => Ok(30_000),
        Some(v) => {
            let ms = parse_duration_ms(v)
                .or_else(|| v.parse::<i64>().ok().map(|s| s * 1000))
                .ok_or_else(|| ApiError::validation("timeout must look like 30s or 2m"))?;
            Ok(ms.clamp(0, MAX_WAIT_MS))
        }
    }
}

/// Polls until `count` messages match or the timeout elapses, waking up on every new message.
async fn wait_for(state: &AppState, query: &ListQuery, count: i64, timeout: i64) -> ApiResult<(bool, messages::Page)> {
    let mut rx = state.events.subscribe();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout as u64);
    loop {
        let page = messages::list(&state.db, query).await?;
        if page.total >= count {
            return Ok((true, page));
        }
        loop {
            match tokio::time::timeout_at(deadline, rx.recv()).await {
                Err(_) => return Ok((false, page)),
                Ok(Ok(e)) if matches!(e.kind, EventKind::MessageReceived) && e.project_id == query.project_id => break,
                Ok(Ok(_)) => continue,
                Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => break,
                Ok(Err(_)) => return Ok((false, page)),
            }
        }
    }
}

async fn details(state: &AppState, page: &messages::Page, max: usize) -> ApiResult<Vec<Detail>> {
    let mut out = Vec::new();
    for item in page.items.iter().take(max) {
        out.push(messages::load_detail(&state.db, &item.id, &state.public_url).await?);
    }
    Ok(out)
}

/// `GET /projects/{p}/messages/wait?to=bob@example.com&subject=Welcome&count=1&timeout=30s`
///
/// Returns `200` with full message details once enough messages match, `408` on timeout.
/// Use `since=` (e.g. a timestamp taken before the action under test) to ignore older mail.
async fn wait(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path(project): Path<String>,
    Query(filters): Query<MessageParams>,
    Query(params): Query<WaitParams>,
) -> ApiResult<Response> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    let count = params.count.unwrap_or(1).clamp(1, 500);
    let timeout = timeout_ms(params.timeout.as_deref())?;
    let mut query = build_query(&state, &project.id, &filters).await?;
    query.limit = count.max(filters.limit.unwrap_or(count));
    let (matched, page) = wait_for(&state, &query, count, timeout).await?;
    let items = details(&state, &page, query.limit as usize).await?;
    let status = if matched { StatusCode::OK } else { StatusCode::REQUEST_TIMEOUT };
    let body = json!({
        "matched": matched,
        "expected": count,
        "total": page.total,
        "messages": items,
        "error": (!matched).then(|| json!({ "code": "wait.timeout", "message": format!("expected {count} message(s), found {}", page.total) })),
    });
    Ok((status, Json(body)).into_response())
}

#[derive(Debug, Default, Deserialize)]
struct LatestParams {
    /// Optionally wait up to this long for a first match.
    wait: Option<String>,
}

/// Most recent matching message, with `links` and `codes` extracted.
async fn latest(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path(project): Path<String>,
    Query(filters): Query<MessageParams>,
    Query(params): Query<LatestParams>,
) -> ApiResult<Json<Detail>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    let mut query = build_query(&state, &project.id, &filters).await?;
    query.limit = 1;
    query.oldest_first = false;
    let timeout = match &params.wait {
        Some(w) => timeout_ms(Some(w))?,
        None => 0,
    };
    let (_, page) = wait_for(&state, &query, 1, timeout).await?;
    let first = page.items.first().ok_or_else(|| ApiError::not_found("message"))?;
    Ok(Json(messages::load_detail(&state.db, &first.id, &state.public_url).await?))
}

#[derive(Debug, Default, Deserialize)]
struct AssertInput {
    #[serde(flatten)]
    filters: MessageParams,
    /// Exact number of matching messages.
    count: Option<i64>,
    min: Option<i64>,
    max: Option<i64>,
    /// Wait up to this long for `count`/`min` to be reached (default: no wait).
    timeout: Option<String>,
    /// Every matching message must contain this text in its body.
    body_contains: Option<String>,
    /// Every matching message must have at least this many attachments.
    min_attachments: Option<i64>,
}

/// `POST /projects/{p}/assert` — `200 {"passed": true}` or `417` with the failures.
async fn assert(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path(project): Path<String>,
    Json(input): Json<AssertInput>,
) -> ApiResult<Response> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    let mut query = build_query(&state, &project.id, &input.filters).await?;
    query.limit = 100;
    let target = input.count.or(input.min).unwrap_or(1);
    let timeout = match &input.timeout {
        Some(t) => timeout_ms(Some(t))?,
        None => 0,
    };
    let (_, page) = wait_for(&state, &query, target, timeout).await?;
    let mut failures = Vec::new();
    let actual = page.total;
    if let Some(c) = input.count {
        if actual != c {
            failures.push(format!("expected exactly {c} message(s), found {actual}"));
        }
    }
    if let Some(min) = input.min {
        if actual < min {
            failures.push(format!("expected at least {min} message(s), found {actual}"));
        }
    }
    if let Some(max) = input.max {
        if actual > max {
            failures.push(format!("expected at most {max} message(s), found {actual}"));
        }
    }
    if input.count.is_none() && input.min.is_none() && input.max.is_none() && actual == 0 {
        failures.push("expected at least one matching message, found none".into());
    }
    if input.body_contains.is_some() || input.min_attachments.is_some() {
        for d in details(&state, &page, 100).await? {
            if let Some(needle) = &input.body_contains {
                let hay = format!("{} {}", d.text.as_deref().unwrap_or_default(), d.html.as_deref().unwrap_or_default());
                if !hay.contains(needle.as_str()) {
                    failures.push(format!("message {} does not contain {needle:?}", d.summary.id));
                }
            }
            if let Some(min) = input.min_attachments {
                if (d.attachments.len() as i64) < min {
                    failures.push(format!("message {} has {} attachment(s), expected at least {min}", d.summary.id, d.attachments.len()));
                }
            }
        }
    }
    let passed = failures.is_empty();
    let status = if passed { StatusCode::OK } else { StatusCode::EXPECTATION_FAILED };
    Ok((status, Json(json!({ "passed": passed, "actual": actual, "failures": failures, "messages": page.items }))).into_response())
}
