//! Message ingestion shared by SMTP, the import API and the demo seeder: routing to the right
//! project/inbox, storage, retention cap and event publication.
//!
//! Routing order:
//! 1. SMTP AUTH username → the inbox owning the credentials (an `X-Mailcove-Inbox: <slug>` header
//!    or a recipient pattern may then pick another inbox **of the same project**);
//! 2. without authentication: `X-Mailcove-Inbox: <project>/<inbox>` (or `<project>`), then
//!    recipient patterns of any inbox, then the default inbox of the default project.

use crate::db::now_ms;
use crate::error::ApiResult;
use crate::events::{Event, EventKind};
use crate::mail::parse::{self, Indexed};
use crate::state::{AppState, Metrics};
use crate::store::inboxes::{self, InboxRow};
use crate::store::messages::{self, Placement, Summary};
use crate::store::projects;
use crate::util::glob_match;

pub struct Envelope {
    pub from: String,
    pub to: Vec<String>,
    pub remote_addr: String,
    /// Inbox resolved from SMTP AUTH credentials.
    pub auth_inbox: Option<InboxRow>,
    pub smtp_username: Option<String>,
}

fn recipients<'a>(env: &'a Envelope, idx: &'a Indexed) -> impl Iterator<Item = &'a str> {
    env.to.iter().map(String::as_str).chain(idx.to.iter().chain(&idx.cc).chain(&idx.bcc).map(|a| a.address.as_str()))
}

fn matches_patterns(inbox: &InboxRow, env: &Envelope, idx: &Indexed) -> bool {
    if inbox.expires_at.map(|e| e <= now_ms()).unwrap_or(false) {
        return false;
    }
    let patterns = inbox.patterns();
    recipients(env, idx).any(|r| patterns.iter().any(|p| glob_match(p, r)))
}

pub async fn route(state: &AppState, env: &Envelope, idx: &Indexed) -> ApiResult<InboxRow> {
    let db = &state.db;
    if let Some(auth) = &env.auth_inbox {
        if let Some(header) = &idx.routing_header {
            let slug = header.rsplit('/').next().unwrap_or(header).trim();
            if let Ok(inbox) = inboxes::get(db, &auth.project_id, slug).await {
                return Ok(inbox);
            }
        }
        if auth.kind == "default" {
            for inbox in inboxes::with_patterns(db, Some(&auth.project_id)).await? {
                if matches_patterns(&inbox, env, idx) {
                    return Ok(inbox);
                }
            }
        }
        return Ok(auth.clone());
    }
    if let Some(header) = &idx.routing_header {
        let (project, inbox) = match header.split_once('/') {
            Some((p, i)) => (p.trim(), Some(i.trim())),
            None => (header.trim(), None),
        };
        if let Ok(project) = projects::get(db, project).await {
            let found = match inbox {
                Some(slug) => inboxes::get(db, &project.id, slug).await,
                None => inboxes::default_for(db, &project.id).await,
            };
            if let Ok(found) = found {
                return Ok(found);
            }
        } else if inbox.is_none() {
            // `X-Mailcove-Inbox: <inbox>` targets an inbox of the default project.
            if let Ok(default) = projects::get(db, projects::DEFAULT_SLUG).await {
                if let Ok(found) = inboxes::get(db, &default.id, project).await {
                    return Ok(found);
                }
            }
        }
    }
    for inbox in inboxes::with_patterns(db, None).await? {
        if matches_patterns(&inbox, env, idx) {
            return Ok(inbox);
        }
    }
    let project = match projects::get(db, projects::DEFAULT_SLUG).await {
        Ok(p) => p,
        Err(_) => {
            // The default project was renamed or deleted: fall back to the oldest project.
            let id: String = sqlx::query_scalar("SELECT id FROM projects ORDER BY created_at LIMIT 1").fetch_one(db).await?;
            projects::get(db, &id).await?
        }
    };
    inboxes::default_for(db, &project.id).await
}

/// Stores an already-routed message captured by SMTP, the import API or the demo seeder.
pub async fn store(state: &AppState, inbox: &InboxRow, env: &Envelope, raw: &[u8], idx: &Indexed) -> ApiResult<Summary> {
    store_in(state, inbox, env, raw, idx, Placement::default()).await
}

/// Stores a message in a folder of an inbox. Only `INBOX` counts as received mail: a message
/// put in another folder by an IMAP client fires no webhook and wakes no waiter.
pub async fn store_in(
    state: &AppState,
    inbox: &InboxRow,
    env: &Envelope,
    raw: &[u8],
    idx: &Indexed,
    placement: Placement<'_>,
) -> ApiResult<Summary> {
    let summary = messages::insert(
        &state.db,
        messages::Incoming {
            project_id: &inbox.project_id,
            inbox_id: &inbox.id,
            envelope_from: &env.from,
            envelope_to: &env.to,
            remote_addr: &env.remote_addr,
            smtp_username: env.smtp_username.as_deref(),
            raw,
            parsed: idx,
            placement,
        },
    )
    .await?;
    Metrics::inc(&state.metrics.messages_received);

    let project = projects::get(&state.db, &inbox.project_id).await?;
    let cap = project.max_messages.unwrap_or(state.config.retention.default_max_messages as i64);
    if cap > 0 {
        let pruned = messages::prune_to(&state.db, &project.id, cap).await?;
        if pruned > 0 {
            state.events.publish(Event {
                kind: EventKind::MessagesCleared,
                project_id: project.id.clone(),
                inbox_id: None,
                message_id: None,
                data: None,
            });
        }
    }
    if summary.folder == messages::INBOX {
        state.events.publish(Event {
            kind: EventKind::MessageReceived,
            project_id: summary.project_id.clone(),
            inbox_id: Some(summary.inbox_id.clone()),
            message_id: Some(summary.id.clone()),
            data: Some(serde_json::to_value(&summary)?),
        });
    } else {
        // Lists and IMAP sessions refresh; nothing is announced as received.
        state.events.publish(Event {
            kind: EventKind::MessagesCleared,
            project_id: summary.project_id.clone(),
            inbox_id: Some(summary.inbox_id.clone()),
            message_id: None,
            data: None,
        });
    }
    tracing::info!(id = %summary.id, project = %project.slug, inbox = %inbox.slug, folder = %summary.folder, size = raw.len(), "message stored");
    Ok(summary)
}

/// Routes and stores a raw message (import API, demo data).
pub async fn ingest_raw(state: &AppState, env: Envelope, raw: &[u8]) -> ApiResult<Summary> {
    let idx = parse::index(raw);
    let inbox = route(state, &env, &idx).await?;
    store(state, &inbox, &env, raw, &idx).await
}
