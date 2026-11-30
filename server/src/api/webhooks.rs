//! `/projects/{project}/webhooks`: CRUD, test delivery, delivery history and redelivery.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::project_with_role;
use crate::auth::{Auth, ClientIp};
use crate::authz::ProjectRole;
use crate::crypto;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::store::webhooks::{self as store, WebhookInput};
use crate::store::{audit, inboxes};
use crate::webhooks::{self, EVENT_RECEIVED, EVENT_TEST};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/projects/{project}/webhooks", get(list).post(create))
        .route("/projects/{project}/webhooks/{id}", get(get_one).put(update).delete(remove))
        .route("/projects/{project}/webhooks/{id}/test", post(test))
        .route("/projects/{project}/webhooks/{id}/rotate-secret", post(rotate))
        .route("/projects/{project}/webhooks/{id}/deliveries", get(deliveries))
        .route("/projects/{project}/webhooks/{id}/deliveries/{delivery}/retry", post(retry))
}

fn new_secret() -> String {
    format!("whsec_{}", crypto::random_token(24))
}

async fn validate(state: &AppState, project_id: &str, input: &WebhookInput) -> ApiResult<()> {
    input.validate()?;
    if let Some(inbox) = &input.inbox_id {
        let found = inboxes::by_id(&state.db, inbox).await?;
        if found.project_id != project_id {
            return Err(ApiError::not_found("inbox"));
        }
    }
    webhooks::check_destination(&input.url, state.config.webhooks.allow_private_networks).await
}

async fn list(State(state): State<AppState>, Auth(p): Auth, Path(project): Path<String>) -> ApiResult<Json<Vec<store::Webhook>>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    Ok(Json(store::list(&state.db, &project.id).await?.into_iter().map(store::Webhook::from).collect()))
}

async fn get_one(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path((project, id)): Path<(String, String)>,
) -> ApiResult<Json<store::Webhook>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    Ok(Json(store::get(&state.db, &project.id, &id).await?.into()))
}

async fn create(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path(project): Path<String>,
    Json(input): Json<WebhookInput>,
) -> ApiResult<(StatusCode, Json<store::Webhook>)> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    validate(&state, &project.id, &input).await?;
    let hook = store::create(&state.db, &project.id, &input, &new_secret()).await?;
    audit::record(&state.db, &p.actor(), "webhook.created", &hook.name, Some(&project.id), &ip.to_string()).await;
    Ok((StatusCode::CREATED, Json(hook.into())))
}

async fn update(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, id)): Path<(String, String)>,
    Json(input): Json<WebhookInput>,
) -> ApiResult<Json<store::Webhook>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    store::get(&state.db, &project.id, &id).await?;
    validate(&state, &project.id, &input).await?;
    let hook = store::update(&state.db, &project.id, &id, &input).await?;
    audit::record(&state.db, &p.actor(), "webhook.updated", &hook.name, Some(&project.id), &ip.to_string()).await;
    Ok(Json(hook.into()))
}

async fn remove(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, id)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    let hook = store::get(&state.db, &project.id, &id).await?;
    store::delete(&state.db, &project.id, &id).await?;
    audit::record(&state.db, &p.actor(), "webhook.deleted", &hook.name, Some(&project.id), &ip.to_string()).await;
    Ok(StatusCode::NO_CONTENT)
}

async fn rotate(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Path((project, id)): Path<(String, String)>,
) -> ApiResult<Json<store::Webhook>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    let hook = store::get(&state.db, &project.id, &id).await?;
    store::rotate_secret(&state.db, &hook.id, &new_secret()).await?;
    audit::record(&state.db, &p.actor(), "webhook.secret_rotated", &hook.name, Some(&project.id), &ip.to_string()).await;
    Ok(Json(store::get(&state.db, &project.id, &id).await?.into()))
}

/// Sends a test delivery with the latest message of the project (or an empty list) right now.
async fn test(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path((project, id)): Path<(String, String)>,
) -> ApiResult<Json<serde_json::Value>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    let hook = store::get(&state.db, &project.id, &id).await?;
    let latest: Option<String> = sqlx::query_scalar(
        "SELECT id FROM messages WHERE project_id = ?1 AND (?2 IS NULL OR inbox_id = ?2) ORDER BY received_at DESC LIMIT 1",
    )
    .bind(&project.id)
    .bind(&hook.inbox_id)
    .fetch_optional(&state.db)
    .await?;
    let ids: Vec<String> = latest.into_iter().collect();
    let delivery = store::enqueue(&state.db, &hook.id, EVENT_TEST, &ids).await?;
    state.webhook_wakeup.notify_one();
    let preview = webhooks::build_payload(&state, &hook, &delivery, EVENT_TEST, &ids).await?;
    Ok(Json(json!({ "delivery_id": delivery, "payload": preview })))
}

#[derive(Deserialize)]
struct DeliveryQuery {
    limit: Option<i64>,
}

async fn deliveries(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path((project, id)): Path<(String, String)>,
    Query(q): Query<DeliveryQuery>,
) -> ApiResult<Json<Vec<store::Delivery>>> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    let hook = store::get(&state.db, &project.id, &id).await?;
    Ok(Json(store::deliveries(&state.db, &hook.id, q.limit.unwrap_or(50)).await?))
}

async fn retry(
    State(state): State<AppState>,
    Auth(p): Auth,
    Path((project, id, delivery)): Path<(String, String, String)>,
) -> ApiResult<StatusCode> {
    let (project, _) = project_with_role(&state, &p, &project, ProjectRole::Admin).await?;
    let hook = store::get(&state.db, &project.id, &id).await?;
    let d = store::get_delivery(&state.db, &hook.id, &delivery).await?;
    if d.event != EVENT_RECEIVED && d.event != EVENT_TEST {
        return Err(ApiError::validation("unsupported event"));
    }
    store::retry(&state.db, &d.id).await?;
    state.webhook_wakeup.notify_one();
    Ok(StatusCode::ACCEPTED)
}
