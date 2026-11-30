//! Periodic housekeeping: message retention per project, expiry of temporary inboxes, and
//! cleanup of sessions, share links, OIDC states, audit log and webhook history.

use std::time::Duration;

use crate::db::now_ms;
use crate::events::{Event, EventKind};
use crate::state::AppState;
use crate::store::{audit, shares, webhooks};

pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        let every = Duration::from_secs(state.config.retention.sweep_interval_secs.max(5));
        let mut tick = tokio::time::interval(every);
        loop {
            tick.tick().await;
            if let Err(e) = sweep(&state).await {
                tracing::warn!(error = %e, "retention sweep failed");
            }
        }
    });
}

pub async fn sweep(state: &AppState) -> anyhow::Result<()> {
    let db = &state.db;
    let now = now_ms();
    let default_hours = state.config.retention.default_hours as i64;

    let projects: Vec<(String, Option<i64>)> = sqlx::query_as("SELECT id, retention_hours FROM projects").fetch_all(db).await?;
    for (project_id, hours) in projects {
        let hours = hours.unwrap_or(default_hours);
        if hours <= 0 {
            continue;
        }
        let deleted = sqlx::query("DELETE FROM messages WHERE project_id = ? AND received_at < ?")
            .bind(&project_id)
            .bind(now - hours * 3_600_000)
            .execute(db)
            .await?
            .rows_affected();
        if deleted > 0 {
            tracing::info!(project = %project_id, deleted, "retention removed old messages");
            state.events.publish(Event { kind: EventKind::MessagesCleared, project_id, inbox_id: None, message_id: None, data: None });
        }
    }

    let expired: Vec<(String, String)> =
        sqlx::query_as("SELECT id, project_id FROM inboxes WHERE kind = 'temporary' AND expires_at IS NOT NULL AND expires_at <= ?")
            .bind(now)
            .fetch_all(db)
            .await?;
    for (inbox_id, project_id) in expired {
        sqlx::query("DELETE FROM inboxes WHERE id = ?").bind(&inbox_id).execute(db).await?;
        tracing::info!(inbox = %inbox_id, "temporary inbox expired");
        state.events.publish(Event { kind: EventKind::InboxChanged, project_id, inbox_id: Some(inbox_id), message_id: None, data: None });
    }

    sqlx::query("DELETE FROM sessions WHERE expires_at <= ?").bind(now).execute(db).await?;
    sqlx::query("DELETE FROM oidc_states WHERE created_at <= ?").bind(now - 600_000).execute(db).await?;
    shares::purge_expired(db).await.map_err(|e| anyhow::anyhow!(e.message))?;
    audit::prune(db, 90).await.map_err(|e| anyhow::anyhow!(e.message))?;
    webhooks::prune_deliveries(db, 14).await.map_err(|e| anyhow::anyhow!(e.message))?;
    Ok(())
}
