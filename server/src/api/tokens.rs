//! `/tokens`: personal API tokens of the signed-in user.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::auth::{Auth, ClientIp};
use crate::authz::{PrincipalKind, ProjectRole};
use crate::db::now_ms;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::store::{audit, projects, tokens};

pub fn routes() -> Router<AppState> {
    Router::new().route("/tokens", get(list).post(create)).route("/tokens/{id}", delete(remove))
}

async fn list(State(state): State<AppState>, Auth(p): Auth) -> ApiResult<Json<Vec<tokens::Token>>> {
    let Some(user_id) = &p.user_id else { return Ok(Json(vec![])) };
    Ok(Json(tokens::list_for_user(&state.db, user_id).await?.into_iter().map(tokens::Token::from).collect()))
}

#[derive(Deserialize)]
struct CreateInput {
    name: String,
    /// Restrict the token to one project (id or slug).
    project: Option<String>,
    /// Cap the role the token can exercise (default: admin, i.e. the user's own rights).
    role: Option<ProjectRole>,
    expires_in_days: Option<i64>,
}

async fn create(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Json(input): Json<CreateInput>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    if p.kind != PrincipalKind::Session {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "token.session_required", "personal tokens are created from a signed-in session"));
    }
    let user_id = p.require_user()?;
    let project_id = match &input.project {
        Some(id) => {
            let project = projects::get(&state.db, id).await?;
            p.require_project(&state.db, &project.id, ProjectRole::Viewer).await?;
            Some(project.id)
        }
        None => None,
    };
    let expires_at = input.expires_in_days.filter(|d| *d > 0).map(|d| now_ms() + d.min(3650) * 86_400_000);
    let (token, secret) = tokens::create(
        &state.db,
        tokens::NewToken {
            name: &input.name,
            user_id: Some(user_id),
            project_id: project_id.as_deref(),
            role: input.role.unwrap_or(ProjectRole::Admin),
            created_by: &p.actor(),
            expires_at,
        },
    )
    .await?;
    audit::record(&state.db, &p.actor(), "token.created", &token.name, project_id.as_deref(), &ip.to_string()).await;
    Ok((StatusCode::CREATED, Json(json!({ "token": token, "secret": secret }))))
}

async fn remove(State(state): State<AppState>, Auth(p): Auth, ClientIp(ip): ClientIp, Path(id): Path<String>) -> ApiResult<StatusCode> {
    let token = tokens::get(&state.db, &id).await?;
    if token.user_id.is_none() || token.user_id != p.user_id {
        return Err(ApiError::not_found("token"));
    }
    tokens::delete(&state.db, &id).await?;
    audit::record(&state.db, &p.actor(), "token.revoked", &token.name, None, &ip.to_string()).await;
    Ok(StatusCode::NO_CONTENT)
}
