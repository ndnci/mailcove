//! `/events`: Server-Sent Events stream of project activity for the UI and integrations.
//!
//! SSE is used instead of WebSockets: one-way, plain HTTP, automatic reconnection in browsers,
//! proxy-friendly, and no extra dependency.

use std::collections::HashMap;
use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::routing::get;
use axum::Router;
use futures_util::stream::{self, Stream};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;

use crate::auth::Auth;
use crate::authz::Principal;
use crate::error::ApiResult;
use crate::state::AppState;
use crate::store::projects;

pub fn routes() -> Router<AppState> {
    Router::new().route("/events", get(events))
}

#[derive(Deserialize)]
struct EventsQuery {
    /// Only events of this project (id or slug).
    project: Option<String>,
}

struct Ctx {
    state: AppState,
    principal: Principal,
    rx: tokio::sync::broadcast::Receiver<crate::events::Event>,
    project: Option<String>,
    allowed: HashMap<String, bool>,
}

async fn events(
    State(state): State<AppState>,
    Auth(p): Auth,
    Query(q): Query<EventsQuery>,
) -> ApiResult<Sse<impl Stream<Item = Result<SseEvent, Infallible>>>> {
    let project = match &q.project {
        Some(id) => {
            let row = projects::get(&state.db, id).await?;
            p.require_project(&state.db, &row.id, crate::authz::ProjectRole::Viewer).await?;
            Some(row.id)
        }
        None => None,
    };
    let ctx = Ctx { rx: state.events.subscribe(), state, principal: p, project, allowed: HashMap::new() };
    let hello = stream::once(async { Ok(SseEvent::default().event("ready").data("{}")) });
    let updates = stream::unfold(ctx, |mut ctx| async move {
        loop {
            match ctx.rx.recv().await {
                Ok(event) => {
                    if ctx.project.as_deref().map(|p| p != event.project_id).unwrap_or(false) {
                        continue;
                    }
                    let allowed = match ctx.allowed.get(&event.project_id) {
                        Some(a) => *a,
                        None => {
                            let a = ctx.principal.project_role(&ctx.state.db, &event.project_id).await.ok().flatten().is_some();
                            ctx.allowed.insert(event.project_id.clone(), a);
                            a
                        }
                    };
                    if !allowed {
                        continue;
                    }
                    let data = serde_json::to_string(&event).unwrap_or_default();
                    return Some((Ok(SseEvent::default().event("message").data(data)), ctx));
                }
                // The client missed events: tell it to refetch.
                Err(RecvError::Lagged(_)) => return Some((Ok(SseEvent::default().event("resync").data("{}")), ctx)),
                Err(RecvError::Closed) => return None,
            }
        }
    });
    Ok(Sse::new(futures_util::StreamExt::chain(hello, updates)).keep_alive(KeepAlive::new().interval(Duration::from_secs(15))))
}
