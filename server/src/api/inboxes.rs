//! `/projects/{project}/inboxes`: inboxes, temporary inboxes, SMTP credentials and simulation.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::project_with_role;
use crate::auth::{Auth, ClientIp};
use crate::authz::ProjectRole;
use crate::crypto;
use crate::db::now_ms;
use crate::error::{ApiError, ApiResult};
use crate::events::{Event, EventKind};
use crate::mail::search::parse_duration_ms;
use crate::state::AppState;
use crate::store::audit;
use crate::store::inboxes::{self, Simulation};
use crate::util::{slugify, validate_name, validate_slug};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/projects/{project}/inboxes", get(list).post(create))
        .route("/projects/{project}/inboxes/{inbox}", get(get_one).patch(update).delete(remove))
        .route("/projects/{project}/inboxes/{inbox}/credentials", post(set_credentials).delete(clear_credentials))
}

async fn list(State(state): State<AppState>, Auth(p): Auth, Path(project): Path<String>) -> ApiResult<Json<Vec<inboxes::Inbox>>> {
    let (row, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    let mut out = Vec::new();
    for inbox in inboxes::list(&state.db, &row.id).await? {
        out.push(inboxes::to_dto(&state.db, inbox).await?);
    }
    Ok(Json(out))
}

async fn get_one(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path((project, inbox)): Path<(String, String)>,
) -> ApiResult<Json<inboxes::Inbox>> {
    let (row, _) = project_with_role(&state, &p, &project, ProjectRole::Viewer).await?;
    let inbox = inboxes::get(&state.db, &row.id, &inbox).await?;
    Ok(Json(inboxes::to_dto(&state.db, inbox).await?))
}

#[derive(Deserialize)]
struct CreateInput {
    name: Option<String>,
    slug: Option<String>,
    /// Temporary inboxes are deleted with their messages when they expire.
    #[serde(default)]
    temporary: bool,
    /// Lifetime of a temporary inbox: `30m`, `2h`, `7d`… (default 24h).
    ttl: Option<String>,
    #[serde(default)]
    recipient_patterns: Vec<String>,
    /// Generate SMTP credentials right away (returned once).
    #[serde(default)]
    with_credentials: bool,
}

async fn create(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path(project): Path<String>,
    Json(input): Json<CreateInput>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    // Members may create temporary inboxes (CI runs, branches); permanent ones need admin.
    let needed = if input.temporary { ProjectRole::Member } else { ProjectRole::Admin };
    let (project, _) = project_with_role(&state, &p, &project, needed).await?;
    let slug = match (&input.slug, &input.name) {
        (Some(s), _) if !s.is_empty() => s.clone(),
        (_, Some(n)) if !n.trim().is_empty() => slugify(n),
        _ if input.temporary => format!("tmp-{}", crypto::random_alnum(8)),
        _ => return Err(ApiError::validation("name or slug is required")),
    };
    validate_slug(&slug)?;
    let name = input.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| slug.clone());
    validate_name(&name)?;
    inboxes::validate_patterns(&input.recipient_patterns)?;
    let expires_at = if input.temporary {
        let ttl = match &input.ttl {
            Some(t) => parse_duration_ms(t).ok_or_else(|| ApiError::validation("ttl must look like 30m, 2h or 7d"))?,
            None => 86_400_000,
        };
        if !(60_000..=90 * 86_400_000).contains(&ttl) {
            return Err(ApiError::validation("ttl must be between 1 minute and 90 days"));
        }
        Some(now_ms() + ttl)
    } else {
        None
    };
    let inbox = inboxes::create(
        &state.db,
        inboxes::NewInbox {
            project_id: &project.id,
            slug: &slug,
            name: name.trim(),
            temporary: input.temporary,
            expires_at,
            recipient_patterns: &input.recipient_patterns,
        },
    )
    .await?;
    let credentials = if input.with_credentials {
        let username = format!("{}-{}", project.slug, inbox.slug);
        let password = crypto::random_alnum(24);
        let hash = crypto::hash_password(&password)?;
        inboxes::set_credentials(&state.db, &inbox.id, Some(&username), Some(&hash)).await?;
        Some(json!({ "username": username, "password": password }))
    } else {
        None
    };
    audit::record(&state.db, &p.actor(), "inbox.created", &inbox.slug, Some(&project.id), &ip.to_string()).await;
    publish(&state, &project.id, &inbox.id);
    let inbox = inboxes::by_id(&state.db, &inbox.id).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "inbox": inboxes::to_dto(&state.db, inbox).await?, "credentials": credentials, "smtp": smtp_hint(&state) })),
    ))
}

fn smtp_hint(state: &AppState) -> serde_json::Value {
    let c = &state.config.smtp;
    json!({ "hostname": c.hostname, "port": c.listen.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()) })
}

fn publish(state: &AppState, project_id: &str, inbox_id: &str) {
    state.events.publish(Event {
        kind: EventKind::InboxChanged,
        project_id: project_id.into(),
        inbox_id: Some(inbox_id.into()),
        message_id: None,
        data: None,
    });
}

#[derive(Deserialize)]
struct UpdateInput {
    name: Option<String>,
    slug: Option<String>,
    recipient_patterns: Option<Vec<String>>,
    simulation: Option<Simulation>,
    /// Extends (or sets) the lifetime of a temporary inbox from now.
    ttl: Option<String>,
}

async fn update(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, inbox)): Path<(String, String)>,
    Json(input): Json<UpdateInput>,
) -> ApiResult<Json<inboxes::Inbox>> {
    let (project, role) = project_with_role(&state, &p, &project, ProjectRole::Member).await?;
    let inbox = inboxes::get(&state.db, &project.id, &inbox).await?;
    let only_ttl = input.name.is_none() && input.slug.is_none() && input.recipient_patterns.is_none() && input.simulation.is_none();
    if role < ProjectRole::Admin && !(inbox.kind == "temporary" && only_ttl) {
        return Err(ApiError::forbidden());
    }
    if let Some(name) = &input.name {
        validate_name(name)?;
    }
    if let Some(slug) = &input.slug {
        validate_slug(slug)?;
        if inbox.kind == "default" && slug != &inbox.slug {
            return Err(ApiError::validation("the default inbox slug cannot change"));
        }
        let taken: Option<String> = sqlx::query_scalar("SELECT id FROM inboxes WHERE project_id = ? AND slug = ? AND id != ?")
            .bind(&project.id)
            .bind(slug)
            .bind(&inbox.id)
            .fetch_optional(&state.db)
            .await?;
        if taken.is_some() {
            return Err(ApiError::conflict("inbox.slug_taken", "an inbox with this slug already exists in the project"));
        }
    }
    if let Some(patterns) = &input.recipient_patterns {
        inboxes::validate_patterns(patterns)?;
    }
    if let Some(sim) = &input.simulation {
        sim.validate()?;
    }
    let expires_at = match &input.ttl {
        Some(_) if inbox.kind != "temporary" => return Err(ApiError::validation("only temporary inboxes expire")),
        Some(t) => Some(
            now_ms()
                + parse_duration_ms(t)
                    .filter(|d| (60_000..=90 * 86_400_000).contains(d))
                    .ok_or_else(|| ApiError::validation("invalid ttl"))?,
        ),
        None => inbox.expires_at,
    };
    sqlx::query("UPDATE inboxes SET name = COALESCE(?, name), slug = COALESCE(?, slug), recipient_patterns = COALESCE(?, recipient_patterns), simulation = COALESCE(?, simulation), expires_at = ? WHERE id = ?")
        .bind(input.name.as_deref().map(str::trim))
        .bind(&input.slug)
        .bind(input.recipient_patterns.as_ref().map(serde_json::to_string).transpose()?)
        .bind(input.simulation.as_ref().map(serde_json::to_string).transpose()?)
        .bind(expires_at)
        .bind(&inbox.id)
        .execute(&state.db)
        .await?;
    audit::record(&state.db, &p.actor(), "inbox.updated", &inbox.slug, Some(&project.id), &ip.to_string()).await;
    publish(&state, &project.id, &inbox.id);
    Ok(Json(inboxes::to_dto(&state.db, inboxes::by_id(&state.db, &inbox.id).await?).await?))
}

async fn remove(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, inbox)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let (project, role) = project_with_role(&state, &p, &project, ProjectRole::Member).await?;
    let inbox = inboxes::get(&state.db, &project.id, &inbox).await?;
    if inbox.kind == "default" {
        return Err(ApiError::conflict("inbox.default", "the default inbox cannot be deleted"));
    }
    if role < ProjectRole::Admin && inbox.kind != "temporary" {
        return Err(ApiError::forbidden());
    }
    sqlx::query("DELETE FROM inboxes WHERE id = ?").bind(&inbox.id).execute(&state.db).await?;
    audit::record(&state.db, &p.actor(), "inbox.deleted", &inbox.slug, Some(&project.id), &ip.to_string()).await;
    publish(&state, &project.id, &inbox.id);
    state.events.publish(Event {
        kind: EventKind::MessagesCleared,
        project_id: project.id,
        inbox_id: Some(inbox.id),
        message_id: None,
        data: None,
    });
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default)]
struct CredentialsInput {
    username: Option<String>,
    /// Leave empty to generate a strong password.
    password: Option<String>,
}

/// Sets or rotates SMTP credentials. The password is returned once.
async fn set_credentials(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, inbox)): Path<(String, String)>,
    body: Option<Json<CredentialsInput>>,
) -> ApiResult<Json<serde_json::Value>> {
    let input = body.map(|b| b.0).unwrap_or_default();
    let (project, role) = project_with_role(&state, &p, &project, ProjectRole::Member).await?;
    let inbox = inboxes::get(&state.db, &project.id, &inbox).await?;
    if role < ProjectRole::Admin && inbox.kind != "temporary" {
        return Err(ApiError::forbidden());
    }
    let username = input.username.filter(|u| !u.trim().is_empty()).or(inbox.smtp_username.clone()).unwrap_or_else(|| {
        if inbox.kind == "default" {
            project.slug.clone()
        } else {
            format!("{}-{}", project.slug, inbox.slug)
        }
    });
    if username.len() > 100 || username.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(ApiError::validation("username must be 1-100 characters without spaces"));
    }
    let password = match input.password.filter(|p| !p.is_empty()) {
        Some(pw) if pw.len() < 8 => return Err(ApiError::validation("SMTP password must be at least 8 characters")),
        Some(pw) => pw,
        None => crypto::random_alnum(24),
    };
    let hash = crypto::hash_password(&password)?;
    inboxes::set_credentials(&state.db, &inbox.id, Some(username.trim()), Some(&hash)).await?;
    audit::record(&state.db, &p.actor(), "inbox.credentials_set", &inbox.slug, Some(&project.id), &ip.to_string()).await;
    publish(&state, &project.id, &inbox.id);
    Ok(Json(json!({ "username": username.trim(), "password": password, "smtp": smtp_hint(&state) })))
}

async fn clear_credentials(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, inbox)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    let inbox = inboxes::get(&state.db, &project.id, &inbox).await?;
    inboxes::set_credentials(&state.db, &inbox.id, None, None).await?;
    audit::record(&state.db, &p.actor(), "inbox.credentials_cleared", &inbox.slug, Some(&project.id), &ip.to_string()).await;
    publish(&state, &project.id, &inbox.id);
    Ok(StatusCode::NO_CONTENT)
}
