//! `/projects`: projects, members, project tokens and statistics.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::project_with_role;
use crate::auth::{Auth, ClientIp};
use crate::authz::ProjectRole;
use crate::db::now_ms;
use crate::error::{ApiError, ApiResult};
use crate::events::{Event, EventKind};
use crate::state::AppState;
use crate::store::{audit, projects, tokens, users};
use crate::util::{slugify, validate_name, validate_slug};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/projects", get(list).post(create))
        .route("/projects/{project}", get(get_one).patch(update).delete(remove))
        .route("/projects/{project}/stats", get(stats))
        .route("/projects/{project}/members", get(members))
        .route("/projects/{project}/members/{user}", put(set_member).delete(remove_member))
        .route("/projects/{project}/tokens", get(list_tokens).post(create_token))
        .route("/projects/{project}/tokens/{id}", delete(delete_token))
}

async fn list(State(state): State<AppState>, Auth(p): Auth) -> ApiResult<Json<Vec<projects::Project>>> {
    let mut out = Vec::new();
    for id in p.visible_project_ids(&state.db).await? {
        let row = projects::get(&state.db, &id).await?;
        let role = p.project_role(&state.db, &row.id).await?;
        out.push(projects::to_dto(&state.db, row, role).await?);
    }
    Ok(Json(out))
}

async fn get_one(State(state): State<AppState>, Auth(p): Auth, Path(project): Path<String>) -> ApiResult<Json<projects::Project>> {
    let (row, role) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    Ok(Json(projects::to_dto(&state.db, row, Some(role)).await?))
}

#[derive(Deserialize)]
struct ProjectInput {
    name: Option<String>,
    slug: Option<String>,
    description: Option<String>,
    color: Option<String>,
    /// `null` keeps the instance default; `0` keeps messages forever.
    #[serde(default, with = "double_option")]
    retention_hours: Option<Option<i64>>,
    #[serde(default, with = "double_option")]
    max_messages: Option<Option<i64>>,
}

/// Distinguishes a missing field from an explicit `null`.
mod double_option {
    use serde::{Deserialize, Deserializer};
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<i64>>, D::Error> {
        Ok(Some(Option::deserialize(d)?))
    }
}

fn validate_color(color: &str) -> ApiResult<()> {
    let ok = color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if ok {
        Ok(())
    } else {
        Err(ApiError::validation("color must be a #rrggbb value"))
    }
}

fn validate_limits(input: &ProjectInput) -> ApiResult<()> {
    if let Some(Some(h)) = input.retention_hours {
        if !(0..=24 * 365 * 10).contains(&h) {
            return Err(ApiError::validation("retention_hours is out of range"));
        }
    }
    if let Some(Some(m)) = input.max_messages {
        if !(0..=10_000_000).contains(&m) {
            return Err(ApiError::validation("max_messages is out of range"));
        }
    }
    Ok(())
}

async fn create(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Json(input): Json<ProjectInput>,
) -> ApiResult<(StatusCode, Json<projects::Project>)> {
    p.require_instance_admin()?;
    let name = input.name.clone().unwrap_or_default();
    validate_name(&name)?;
    let slug = input.slug.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| slugify(&name));
    validate_slug(&slug)?;
    let color = input.color.clone().unwrap_or_else(|| "#1565d8".into());
    validate_color(&color)?;
    validate_limits(&input)?;
    let row = projects::create(
        &state.db,
        projects::NewProject {
            slug: &slug,
            name: name.trim(),
            description: input.description.as_deref().unwrap_or_default(),
            color: &color,
            retention_hours: input.retention_hours.flatten(),
            max_messages: input.max_messages.flatten(),
        },
    )
    .await?;
    if let Some(user_id) = &p.user_id {
        projects::set_member(&state.db, &row.id, user_id, ProjectRole::Admin).await?;
    }
    audit::record(&state.db, &p.actor(), "project.created", &row.slug, Some(&row.id), &ip.to_string()).await;
    state.events.publish(Event {
        kind: EventKind::ProjectChanged,
        project_id: row.id.clone(),
        inbox_id: None,
        message_id: None,
        data: None,
    });
    Ok((StatusCode::CREATED, Json(projects::to_dto(&state.db, row, Some(ProjectRole::Admin)).await?)))
}

async fn update(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path(project): Path<String>,
    Json(input): Json<ProjectInput>,
) -> ApiResult<Json<projects::Project>> {
    let (row, role) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    if let Some(name) = &input.name {
        validate_name(name)?;
    }
    if let Some(slug) = &input.slug {
        validate_slug(slug)?;
        let taken: Option<String> = sqlx::query_scalar("SELECT id FROM projects WHERE slug = ? AND id != ?")
            .bind(slug)
            .bind(&row.id)
            .fetch_optional(&state.db)
            .await?;
        if taken.is_some() {
            return Err(ApiError::conflict("project.slug_taken", "a project with this slug already exists"));
        }
    }
    if let Some(color) = &input.color {
        validate_color(color)?;
    }
    validate_limits(&input)?;
    sqlx::query(
        "UPDATE projects SET name = COALESCE(?, name), slug = COALESCE(?, slug), description = COALESCE(?, description), color = COALESCE(?, color), \
         retention_hours = CASE WHEN ? THEN ? ELSE retention_hours END, max_messages = CASE WHEN ? THEN ? ELSE max_messages END WHERE id = ?",
    )
    .bind(input.name.as_deref().map(str::trim))
    .bind(&input.slug)
    .bind(&input.description)
    .bind(&input.color)
    .bind(input.retention_hours.is_some())
    .bind(input.retention_hours.flatten())
    .bind(input.max_messages.is_some())
    .bind(input.max_messages.flatten())
    .bind(&row.id)
    .execute(&state.db)
    .await?;
    audit::record(&state.db, &p.actor(), "project.updated", &row.slug, Some(&row.id), &ip.to_string()).await;
    state.events.publish(Event {
        kind: EventKind::ProjectChanged,
        project_id: row.id.clone(),
        inbox_id: None,
        message_id: None,
        data: None,
    });
    let row = projects::get(&state.db, &row.id).await?;
    Ok(Json(projects::to_dto(&state.db, row, Some(role)).await?))
}

async fn remove(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path(project): Path<String>,
) -> ApiResult<StatusCode> {
    p.require_instance_admin()?;
    let row = projects::get(&state.db, &project).await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM projects").fetch_one(&state.db).await?;
    if count <= 1 {
        return Err(ApiError::conflict("project.last", "the last project cannot be deleted"));
    }
    sqlx::query("DELETE FROM projects WHERE id = ?").bind(&row.id).execute(&state.db).await?;
    audit::record(&state.db, &p.actor(), "project.deleted", &row.slug, Some(&row.id), &ip.to_string()).await;
    state.events.publish(Event { kind: EventKind::ProjectChanged, project_id: row.id, inbox_id: None, message_id: None, data: None });
    Ok(StatusCode::NO_CONTENT)
}

/// Totals, per-inbox counts and an hourly histogram of the last 24 hours.
async fn stats(State(state): State<AppState>, Auth(p): Auth, Path(project): Path<String>) -> ApiResult<Json<serde_json::Value>> {
    let (row, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    let db = &state.db;
    let now = now_ms();
    let (total, unread, size, attachments): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(is_read = 0), 0), COALESCE(SUM(size), 0), COALESCE(SUM(attachment_count > 0), 0) FROM messages WHERE project_id = ?",
    )
    .bind(&row.id)
    .fetch_one(db)
    .await?;
    let last_24h: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages WHERE project_id = ? AND received_at >= ?")
        .bind(&row.id)
        .bind(now - 86_400_000)
        .fetch_one(db)
        .await?;
    let hourly: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT (? - received_at) / 3600000 AS bucket, COUNT(*) FROM messages WHERE project_id = ? AND received_at >= ? GROUP BY bucket",
    )
    .bind(now)
    .bind(&row.id)
    .bind(now - 86_400_000)
    .fetch_all(db)
    .await?;
    let mut histogram = vec![0i64; 24];
    for (bucket, count) in hourly {
        if (0..24).contains(&bucket) {
            histogram[23 - bucket as usize] = count;
        }
    }
    let senders: Vec<(String, i64)> = sqlx::query_as(
        "SELECT from_addr, COUNT(*) AS n FROM messages WHERE project_id = ? AND from_addr != '' GROUP BY from_addr ORDER BY n DESC LIMIT 5",
    )
    .bind(&row.id)
    .fetch_all(db)
    .await?;
    let inboxes: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT i.slug, i.name, COUNT(m.id) FROM inboxes i LEFT JOIN messages m ON m.inbox_id = i.id WHERE i.project_id = ? GROUP BY i.id ORDER BY i.created_at",
    )
    .bind(&row.id)
    .fetch_all(db)
    .await?;
    Ok(Json(json!({
        "total": total,
        "unread": unread,
        "size_bytes": size,
        "with_attachments": attachments,
        "last_24h": last_24h,
        "hourly": histogram,
        "top_senders": senders.into_iter().map(|(a, n)| json!({ "address": a, "count": n })).collect::<Vec<_>>(),
        "inboxes": inboxes.into_iter().map(|(s, n, c)| json!({ "slug": s, "name": n, "count": c })).collect::<Vec<_>>(),
    })))
}

async fn members(State(state): State<AppState>, Auth(p): Auth, Path(project): Path<String>) -> ApiResult<Json<Vec<projects::Member>>> {
    let (row, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    Ok(Json(projects::members(&state.db, &row.id).await?))
}

#[derive(Deserialize)]
struct MemberInput {
    role: ProjectRole,
}

/// `{user}` is a user id or email.
async fn set_member(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, user)): Path<(String, String)>,
    Json(input): Json<MemberInput>,
) -> ApiResult<StatusCode> {
    let (row, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    let target = match users::by_email(&state.db, &user).await? {
        Some(u) => u,
        None => users::by_id(&state.db, &user).await?,
    };
    projects::set_member(&state.db, &row.id, &target.id, input.role).await?;
    audit::record(
        &state.db,
        &p.actor(),
        "project.member_set",
        &format!("{} as {}", target.email, input.role.as_str()),
        Some(&row.id),
        &ip.to_string(),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_member(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, user)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let (row, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    projects::remove_member(&state.db, &row.id, &user).await?;
    audit::record(&state.db, &p.actor(), "project.member_removed", &user, Some(&row.id), &ip.to_string()).await;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_tokens(State(state): State<AppState>, Auth(p): Auth, Path(project): Path<String>) -> ApiResult<Json<Vec<tokens::Token>>> {
    let (row, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    Ok(Json(tokens::list_for_project(&state.db, &row.id).await?.into_iter().map(tokens::Token::from).collect()))
}

#[derive(Deserialize)]
struct TokenInput {
    name: String,
    #[serde(default = "viewer")]
    role: ProjectRole,
    expires_in_days: Option<i64>,
}

fn viewer() -> ProjectRole {
    ProjectRole::Viewer
}

async fn create_token(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path(project): Path<String>,
    Json(input): Json<TokenInput>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let (row, role) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    let granted = input.role.min(role);
    let expires_at = input.expires_in_days.filter(|d| *d > 0).map(|d| now_ms() + d.min(3650) * 86_400_000);
    let (token, secret) = tokens::create(
        &state.db,
        tokens::NewToken { name: &input.name, user_id: None, project_id: Some(&row.id), role: granted, created_by: &p.actor(), expires_at },
    )
    .await?;
    audit::record(&state.db, &p.actor(), "token.created", &token.name, Some(&row.id), &ip.to_string()).await;
    Ok((StatusCode::CREATED, Json(json!({ "token": token, "secret": secret }))))
}

async fn delete_token(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, id)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let (row, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    let token = tokens::get(&state.db, &id).await?;
    if token.project_id.as_deref() != Some(row.id.as_str()) || token.user_id.is_some() {
        return Err(ApiError::not_found("token"));
    }
    tokens::delete(&state.db, &id).await?;
    audit::record(&state.db, &p.actor(), "token.revoked", &token.name, Some(&row.id), &ip.to_string()).await;
    Ok(StatusCode::NO_CONTENT)
}
