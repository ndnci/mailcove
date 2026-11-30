//! HTTP API (`/api/v1`), health/metrics endpoints and the embedded UI.

mod auth;
mod automation;
mod events;
mod inboxes;
mod messages;
mod projects;
mod share;
mod system;
mod tokens;
mod users;
mod webhooks;

use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderValue};
use axum::Router;
use tower_http::compression::CompressionLayer;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::authz::{Principal, ProjectRole};
use crate::error::ApiResult;
use crate::state::AppState;
use crate::store::{messages as message_store, projects as project_store};

pub fn router(state: AppState) -> Router {
    let import_limit = (state.config.smtp.max_message_size * 8).max(64 * 1024 * 1024);
    let api = Router::new()
        .merge(system::routes())
        .merge(auth::routes())
        .merge(users::routes())
        .merge(projects::routes())
        .merge(inboxes::routes())
        .merge(messages::routes().layer(DefaultBodyLimit::max(import_limit)))
        .merge(automation::routes())
        .merge(webhooks::routes())
        .merge(tokens::routes())
        .merge(share::routes())
        .merge(events::routes());

    Router::new()
        .nest("/api/v1", api)
        .merge(system::probes())
        .merge(crate::ui::routes())
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .layer(CompressionLayer::new())
        .layer(SetResponseHeaderLayer::if_not_present(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
        .layer(SetResponseHeaderLayer::if_not_present(header::REFERRER_POLICY, HeaderValue::from_static("same-origin")))
        .layer(SetResponseHeaderLayer::if_not_present(header::X_FRAME_OPTIONS, HeaderValue::from_static("SAMEORIGIN")))
        .layer(
            TraceLayer::new_for_http().make_span_with(
                |req: &axum::http::Request<_>| tracing::debug_span!("http", method = %req.method(), path = %req.uri().path()),
            ),
        )
        .layer(tower_http::timeout::TimeoutLayer::with_status_code(axum::http::StatusCode::REQUEST_TIMEOUT, Duration::from_secs(330)))
        .with_state(state)
}

/// Resolves a project by id or slug and checks the caller's role on it.
pub async fn project_with_role(
    state: &AppState,
    p: &Principal,
    id_or_slug: &str,
    needed: ProjectRole,
) -> ApiResult<(project_store::ProjectRow, ProjectRole)> {
    let project = project_store::get(&state.db, id_or_slug).await?;
    let role = p.require_project(&state.db, &project.id, needed).await?;
    Ok((project, role))
}

/// Loads a message and checks the caller's role on its project.
pub async fn message_with_role(state: &AppState, p: &Principal, id: &str, needed: ProjectRole) -> ApiResult<message_store::SummaryRow> {
    let row = message_store::get_row(&state.db, id).await?;
    p.require_project(&state.db, &row.project_id, needed).await.map_err(|e| {
        if e.code == "not_found" {
            crate::error::ApiError::not_found("message")
        } else {
            e
        }
    })?;
    Ok(row)
}

/// `filename*=` safe `Content-Disposition` value.
pub fn disposition(kind: &str, filename: &str) -> String {
    let ascii: String = filename.chars().map(|c| if c.is_ascii_alphanumeric() || "._- ".contains(c) { c } else { '_' }).collect();
    let encoded: String = filename
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"._-".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    format!("{kind}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}
