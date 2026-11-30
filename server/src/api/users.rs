//! `/users` (instance admins) and `/audit`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::auth::{self, Auth, ClientIp};
use crate::authz::ProjectRole;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::store::{audit, projects, users};
use crate::util::{validate_email, validate_password};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(list).post(create))
        .route("/users/{id}", get(get_one).patch(update).delete(remove))
        .route("/audit", get(audit_log))
}

async fn list(State(state): State<AppState>, Auth(p): Auth) -> ApiResult<Json<Vec<users::User>>> {
    p.require_instance_admin()?;
    Ok(Json(users::list(&state.db).await?.into_iter().map(users::User::from).collect()))
}

async fn get_one(State(state): State<AppState>, Auth(p): Auth, Path(id): Path<String>) -> ApiResult<Json<users::User>> {
    p.require_instance_admin()?;
    Ok(Json(users::by_id(&state.db, &id).await?.into()))
}

#[derive(Deserialize)]
struct ProjectGrant {
    project: String,
    role: ProjectRole,
}

#[derive(Deserialize)]
struct CreateInput {
    email: String,
    #[serde(default)]
    name: String,
    password: Option<String>,
    #[serde(default = "member")]
    role: String,
    #[serde(default)]
    projects: Vec<ProjectGrant>,
}

fn member() -> String {
    "member".into()
}

async fn create(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Json(input): Json<CreateInput>,
) -> ApiResult<(StatusCode, Json<users::User>)> {
    p.require_instance_admin()?;
    validate_email(&input.email)?;
    if !matches!(input.role.as_str(), "admin" | "member") {
        return Err(ApiError::validation("role must be admin or member"));
    }
    if let Some(pw) = &input.password {
        validate_password(pw)?;
    }
    let user = users::create(
        &state.db,
        users::NewUser {
            email: &input.email,
            name: &input.name,
            password: input.password.as_deref(),
            role: &input.role,
            ui_mode: &state.config.ui.default_mode,
            oidc: None,
        },
    )
    .await?;
    for grant in &input.projects {
        let project = projects::get(&state.db, &grant.project).await?;
        projects::set_member(&state.db, &project.id, &user.id, grant.role).await?;
    }
    audit::record(&state.db, &p.actor(), "user.created", &user.email, None, &ip.to_string()).await;
    Ok((StatusCode::CREATED, Json(user.into())))
}

#[derive(Deserialize)]
struct UpdateInput {
    name: Option<String>,
    role: Option<String>,
    disabled: Option<bool>,
    password: Option<String>,
}

async fn update(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path(id): Path<String>,
    Json(input): Json<UpdateInput>,
) -> ApiResult<Json<users::User>> {
    p.require_instance_admin()?;
    let user = users::by_id(&state.db, &id).await?;
    if let Some(role) = &input.role {
        if !matches!(role.as_str(), "admin" | "member") {
            return Err(ApiError::validation("role must be admin or member"));
        }
    }
    let demoting = user.role == "admin" && (input.role.as_deref() == Some("member") || input.disabled == Some(true));
    if demoting && users::active_admins(&state.db).await? <= 1 {
        return Err(ApiError::conflict("user.last_admin", "the last admin cannot be demoted or disabled"));
    }
    if let Some(pw) = &input.password {
        validate_password(pw)?;
        users::set_password(&state.db, &id, pw).await?;
        auth::destroy_user_sessions(&state.db, &id).await?;
    }
    sqlx::query("UPDATE users SET name = COALESCE(?, name), role = COALESCE(?, role), disabled = COALESCE(?, disabled) WHERE id = ?")
        .bind(input.name.as_deref().map(str::trim))
        .bind(&input.role)
        .bind(input.disabled)
        .bind(&id)
        .execute(&state.db)
        .await?;
    if input.disabled == Some(true) {
        auth::destroy_user_sessions(&state.db, &id).await?;
    }
    audit::record(&state.db, &p.actor(), "user.updated", &user.email, None, &ip.to_string()).await;
    Ok(Json(users::by_id(&state.db, &id).await?.into()))
}

async fn remove(State(state): State<AppState>, Auth(p): Auth, ClientIp(ip): ClientIp, Path(id): Path<String>) -> ApiResult<StatusCode> {
    p.require_instance_admin()?;
    let user = users::by_id(&state.db, &id).await?;
    if p.user_id.as_deref() == Some(id.as_str()) {
        return Err(ApiError::conflict("user.self_delete", "you cannot delete your own account"));
    }
    if user.role == "admin" && users::active_admins(&state.db).await? <= 1 {
        return Err(ApiError::conflict("user.last_admin", "the last admin cannot be deleted"));
    }
    sqlx::query("DELETE FROM users WHERE id = ?").bind(&id).execute(&state.db).await?;
    audit::record(&state.db, &p.actor(), "user.deleted", &user.email, None, &ip.to_string()).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AuditQuery {
    limit: Option<i64>,
    before: Option<String>,
}

async fn audit_log(State(state): State<AppState>, Auth(p): Auth, Query(q): Query<AuditQuery>) -> ApiResult<Json<Vec<audit::Entry>>> {
    p.require_instance_admin()?;
    let before = q.before.as_deref().and_then(|b| chrono::DateTime::parse_from_rfc3339(b).ok()).map(|d| d.timestamp_millis());
    Ok(Json(audit::list(&state.db, q.limit.unwrap_or(100), before).await?))
}
