//! Webhook delivery.
//!
//! * A batcher listens to `message_received` events, applies each webhook's inbox/filter and
//!   groups messages (`batch_size` messages or `batch_window_ms`, whichever comes first).
//! * A worker sends due deliveries with retries and exponential backoff. Payloads are rebuilt
//!   from the database on every attempt, so nothing large is queued.
//!
//! Requests are signed: `X-Mailcove-Signature: sha256=HMAC(secret, "<timestamp>.<body>")` with
//! `X-Mailcove-Timestamp` (Unix seconds), so receivers can reject replays.

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

use crate::crypto;
use crate::db::now_ms;
use crate::error::{ApiError, ApiResult};
use crate::events::EventKind;
use crate::mail::parse;
use crate::state::{AppState, Metrics};
use crate::store::messages::{self, Summary};
use crate::store::webhooks::{self as store, WebhookRow};
use crate::store::{inboxes, projects};

pub const EVENT_RECEIVED: &str = "messages.received";
pub const EVENT_TEST: &str = "webhook.test";

pub fn spawn(state: AppState) {
    tokio::spawn(batcher(state.clone()));
    tokio::spawn(worker(state));
}

struct Pending {
    ids: Vec<String>,
    first_at: Instant,
    size: usize,
    window: Duration,
}

async fn batcher(state: AppState) {
    let mut rx = state.events.subscribe();
    let mut buffers: HashMap<String, Pending> = HashMap::new();
    let mut tick = tokio::time::interval(Duration::from_millis(250));
    loop {
        tokio::select! {
            event = rx.recv() => {
                let event = match event {
                    Ok(e) => e,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        tracing::warn!(skipped = n, "webhook batcher lagged behind events");
                        continue;
                    }
                    Err(_) => return,
                };
                if !matches!(event.kind, EventKind::MessageReceived) {
                    continue;
                }
                let Some(summary) = event.data.and_then(|d| serde_json::from_value::<Summary>(d).ok()) else { continue };
                let hooks = match store::enabled_for_project(&state.db, &event.project_id).await {
                    Ok(h) => h,
                    Err(e) => { tracing::warn!(error = %e.message, "cannot load webhooks"); continue; }
                };
                for hook in hooks {
                    if hook.inbox_id.as_deref().map(|i| i != summary.inbox_id).unwrap_or(false) || !hook.filter().matches(&summary) {
                        continue;
                    }
                    let entry = buffers.entry(hook.id.clone()).or_insert_with(|| Pending {
                        ids: vec![],
                        first_at: Instant::now(),
                        size: hook.batch_size.max(1) as usize,
                        window: Duration::from_millis(hook.batch_window_ms.max(0) as u64),
                    });
                    entry.ids.push(summary.id.clone());
                    if entry.ids.len() >= entry.size {
                        let pending = buffers.remove(&hook.id).expect("entry exists");
                        flush(&state, &hook.id, pending.ids).await;
                    }
                }
            }
            _ = tick.tick() => {
                let due: Vec<String> = buffers
                    .iter()
                    .filter(|(_, p)| !p.window.is_zero() && p.first_at.elapsed() >= p.window)
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in due {
                    if let Some(pending) = buffers.remove(&id) {
                        flush(&state, &id, pending.ids).await;
                    }
                }
            }
        }
    }
}

async fn flush(state: &AppState, webhook_id: &str, ids: Vec<String>) {
    if let Err(e) = store::enqueue(&state.db, webhook_id, EVENT_RECEIVED, &ids).await {
        tracing::warn!(error = %e.message, "cannot enqueue webhook delivery");
    }
    state.webhook_wakeup.notify_one();
}

async fn worker(state: AppState) {
    loop {
        match store::claim_due(&state.db, 16).await {
            Ok(rows) if !rows.is_empty() => {
                let mut tasks = Vec::with_capacity(rows.len());
                for row in rows {
                    let state = state.clone();
                    tasks.push(tokio::spawn(async move { attempt(&state, row).await }));
                }
                for t in tasks {
                    let _ = t.await;
                }
                continue;
            }
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e.message, "cannot claim webhook deliveries"),
        }
        tokio::select! {
            _ = state.webhook_wakeup.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(2)) => {}
        }
    }
}

async fn attempt(state: &AppState, row: store::DeliveryRow) {
    let attempts = row.attempts + 1;
    let started = Instant::now();
    let Ok(Some(hook)) = store::by_id(&state.db, &row.webhook_id).await else { return };
    let ids: Vec<String> = serde_json::from_str(&row.message_ids).unwrap_or_default();
    let result = match build_payload(state, &hook, &row.id, &row.event, &ids).await {
        Ok(payload) => send(state, &hook, &row.id, &row.event, &payload).await,
        Err(e) => Err((None, e.message)),
    };
    let duration = started.elapsed().as_millis() as i64;
    let max = state.config.webhooks.max_attempts.max(1) as i64;
    let outcome = match result {
        Ok(status) => {
            Metrics::inc(&state.metrics.webhook_success);
            store::finish(&state.db, &row.id, "success", attempts, Some(status as i64), None, duration, None).await
        }
        Err((status, error)) => {
            Metrics::inc(&state.metrics.webhook_failure);
            tracing::info!(webhook = %hook.id, attempts, error = %error, "webhook delivery failed");
            if attempts >= max {
                store::finish(&state.db, &row.id, "failed", attempts, status, Some(&error), duration, None).await
            } else {
                let backoff = (5_000i64 << (attempts - 1).min(7)).min(600_000);
                store::finish(&state.db, &row.id, "pending", attempts, status, Some(&error), duration, Some(now_ms() + backoff)).await
            }
        }
    };
    if let Err(e) = outcome {
        tracing::warn!(error = %e.message, "cannot record webhook delivery");
    }
}

/// Builds the JSON payload: project, inbox and full messages (headers, bodies, links, codes,
/// attachments with optional base64 content, optional raw source).
pub async fn build_payload(state: &AppState, hook: &WebhookRow, delivery_id: &str, event: &str, ids: &[String]) -> ApiResult<Value> {
    let project = projects::get(&state.db, &hook.project_id).await?;
    let mut items = Vec::new();
    for id in ids {
        let Ok(row) = messages::get_row(&state.db, id).await else { continue };
        let raw = messages::raw(&state.db, id).await?;
        let (user, remote) = (row.smtp_username.clone(), row.remote_addr.clone());
        let mut detail = messages::detail(row.into(), &raw, &state.public_url, &format!("/api/v1/messages/{id}"), user, remote);
        if hook.include_attachments {
            for att in &mut detail.attachments {
                if att.meta.size <= state.config.webhooks.max_inline_attachment {
                    if let Some((_, _, bytes)) = parse::attachment(&raw, att.meta.index) {
                        att.content_base64 = Some(STANDARD.encode(bytes));
                    }
                }
            }
        }
        let mut value = serde_json::to_value(&detail)?;
        if hook.include_raw {
            value["raw_base64"] = Value::String(STANDARD.encode(&raw));
        }
        items.push(value);
    }
    if items.is_empty() && event == EVENT_RECEIVED {
        return Err(ApiError::not_found("messages"));
    }
    let inbox = match &hook.inbox_id {
        Some(id) => inboxes::by_id(&state.db, id).await.ok().map(|i| json!({ "id": i.id, "slug": i.slug, "name": i.name })),
        None => None,
    };
    Ok(json!({
        "event": event,
        "delivery_id": delivery_id,
        "webhook": { "id": hook.id, "name": hook.name },
        "project": { "id": project.id, "slug": project.slug, "name": project.name },
        "inbox": inbox,
        "count": items.len(),
        "messages": items,
        "sent_at": crate::db::to_rfc3339(now_ms()),
    }))
}

async fn send(state: &AppState, hook: &WebhookRow, delivery_id: &str, event: &str, payload: &Value) -> Result<u16, (Option<i64>, String)> {
    check_destination(&hook.url, state.config.webhooks.allow_private_networks).await.map_err(|e| (None, e.message))?;
    let body = serde_json::to_vec(payload).map_err(|e| (None, e.to_string()))?;
    let timestamp = chrono::Utc::now().timestamp().to_string();
    let mut signed = timestamp.clone().into_bytes();
    signed.push(b'.');
    signed.extend_from_slice(&body);
    let signature = format!("sha256={}", crypto::hmac_sha256_hex(&hook.secret, &signed));
    let response = state
        .http
        .post(&hook.url)
        .header("Content-Type", "application/json")
        .header("X-Mailcove-Event", event)
        .header("X-Mailcove-Delivery", delivery_id)
        .header("X-Mailcove-Timestamp", &timestamp)
        .header("X-Mailcove-Signature", signature)
        .body(body)
        .send()
        .await
        .map_err(|e| (None, e.without_url().to_string()))?;
    let status = response.status();
    if status.is_success() {
        Ok(status.as_u16())
    } else {
        Err((Some(status.as_u16() as i64), format!("HTTP {status}")))
    }
}

/// Blocks loopback/private/link-local targets unless explicitly allowed (SSRF protection).
pub async fn check_destination(url: &str, allow_private: bool) -> ApiResult<()> {
    if allow_private {
        return Ok(());
    }
    let parsed = url::Url::parse(url).map_err(|_| ApiError::validation("invalid webhook URL"))?;
    let host = parsed.host_str().ok_or_else(|| ApiError::validation("invalid webhook URL"))?;
    let port = parsed.port_or_known_default().unwrap_or(80);
    let addrs = tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
        .await
        .map_err(|_| ApiError::bad_request("webhook.unresolvable", "webhook host cannot be resolved"))?;
    for addr in addrs {
        if is_private(addr.ip()) {
            return Err(ApiError::bad_request("webhook.private_address", "webhooks to private networks are disabled on this server"));
        }
    }
    Ok(())
}

fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
                || v6.to_ipv4_mapped().map(|v4| is_private(IpAddr::V4(v4))).unwrap_or(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ranges() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "2606:4700::1111"] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn blocks_loopback_when_private_disallowed() {
        assert!(check_destination("http://127.0.0.1:9/x", false).await.is_err());
        assert!(check_destination("http://127.0.0.1:9/x", true).await.is_ok());
    }
}
