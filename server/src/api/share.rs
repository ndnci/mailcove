//! `/share/{token}`: public, read-only access to one message through an expiring link.

use axum::extract::{Path, Query, State};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};

use super::messages::{attachment_response, cid_response, html_response, raw_response, AttachmentQuery, HtmlQuery};
use crate::error::ApiResult;
use crate::state::AppState;
use crate::store::{messages, shares};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/share/{token}", get(get_one))
        .route("/share/{token}/html", get(html))
        .route("/share/{token}/raw", get(raw))
        .route("/share/{token}/attachments/{index}", get(attachment))
        .route("/share/{token}/cid/{cid}", get(cid))
}

async fn get_one(State(state): State<AppState>, Path(token): Path<String>) -> ApiResult<Json<messages::Detail>> {
    let id = shares::resolve(&state.db, &token).await?;
    let row = messages::get_row(&state.db, &id).await?;
    let raw = messages::raw(&state.db, &id).await?;
    let mut detail = messages::detail(row.into(), &raw, &state.public_url, &format!("/api/v1/share/{token}"), None, String::new());
    detail.urls.ui = format!("{}/share/{token}", state.public_url);
    Ok(Json(detail))
}

async fn html(State(state): State<AppState>, Path(token): Path<String>, Query(q): Query<HtmlQuery>) -> ApiResult<Response> {
    let id = shares::resolve(&state.db, &token).await?;
    let raw = messages::raw(&state.db, &id).await?;
    Ok(html_response(&raw, &format!("/api/v1/share/{token}"), q.remote.unwrap_or(true)))
}

async fn raw(State(state): State<AppState>, Path(token): Path<String>) -> ApiResult<Response> {
    let id = shares::resolve(&state.db, &token).await?;
    let row = messages::get_row(&state.db, &id).await?;
    Ok(raw_response(messages::raw(&state.db, &id).await?, &row.subject, true))
}

async fn attachment(
    State(state): State<AppState>,
    Path((token, index)): Path<(String, u32)>,
    Query(q): Query<AttachmentQuery>,
) -> ApiResult<Response> {
    let id = shares::resolve(&state.db, &token).await?;
    attachment_response(&messages::raw(&state.db, &id).await?, index, q.inline.unwrap_or(false))
}

async fn cid(State(state): State<AppState>, Path((token, cid)): Path<(String, String)>) -> ApiResult<Response> {
    let id = shares::resolve(&state.db, &token).await?;
    cid_response(&messages::raw(&state.db, &id).await?, &cid)
}
