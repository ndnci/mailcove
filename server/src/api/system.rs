//! Health probes, Prometheus metrics and public instance information.

use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;

use crate::config::Mode;
use crate::error::ApiResult;
use crate::state::{AppState, Metrics};

pub fn probes() -> Router<AppState> {
    Router::new().route("/healthz", get(healthz)).route("/readyz", get(readyz)).route("/metrics", get(metrics))
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/system", get(info))
}

async fn healthz() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

async fn readyz(State(state): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    sqlx::query("SELECT 1").execute(&state.db).await?;
    Ok(Json(json!({ "status": "ready" })))
}

async fn metrics(State(state): State<AppState>) -> impl IntoResponse {
    let m = &state.metrics;
    let stored: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages").fetch_one(&state.db).await.unwrap_or(0);
    let body = format!(
        "# HELP mailcove_uptime_seconds Seconds since start.\n# TYPE mailcove_uptime_seconds gauge\nmailcove_uptime_seconds {}\n\
         # HELP mailcove_smtp_connections_total SMTP connections accepted.\n# TYPE mailcove_smtp_connections_total counter\nmailcove_smtp_connections_total {}\n\
         # HELP mailcove_smtp_active_connections Open SMTP connections.\n# TYPE mailcove_smtp_active_connections gauge\nmailcove_smtp_active_connections {}\n\
         # HELP mailcove_imap_connections_total IMAP connections accepted.\n# TYPE mailcove_imap_connections_total counter\nmailcove_imap_connections_total {}\n\
         # HELP mailcove_imap_active_connections Open IMAP connections.\n# TYPE mailcove_imap_active_connections gauge\nmailcove_imap_active_connections {}\n\
         # HELP mailcove_messages_received_total Messages stored.\n# TYPE mailcove_messages_received_total counter\nmailcove_messages_received_total {}\n\
         # HELP mailcove_messages_rejected_total Messages rejected (limits and simulation).\n# TYPE mailcove_messages_rejected_total counter\nmailcove_messages_rejected_total {}\n\
         # HELP mailcove_messages_stored Messages currently stored.\n# TYPE mailcove_messages_stored gauge\nmailcove_messages_stored {}\n\
         # HELP mailcove_webhook_deliveries_total Webhook delivery attempts by result.\n# TYPE mailcove_webhook_deliveries_total counter\n\
         mailcove_webhook_deliveries_total{{result=\"success\"}} {}\nmailcove_webhook_deliveries_total{{result=\"failure\"}} {}\n",
        state.started_at.elapsed().as_secs(),
        Metrics::get(&m.smtp_connections),
        Metrics::get(&m.smtp_active),
        Metrics::get(&m.imap_connections),
        Metrics::get(&m.imap_active),
        Metrics::get(&m.messages_received),
        Metrics::get(&m.messages_rejected),
        stored,
        Metrics::get(&m.webhook_success),
        Metrics::get(&m.webhook_failure),
    );
    ([(header::CONTENT_TYPE, "text/plain; version=0.0.4")], body)
}

/// Public, non-sensitive information the UI needs before login.
async fn info(State(state): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let c = &state.config;
    let needs_setup = c.auth_enabled() && crate::store::users::count(&state.db).await? == 0;
    let smtp_port = c.smtp.listen.rsplit(':').next().and_then(|p| p.parse::<u16>().ok());
    let smtps_port = c.smtp.tls_listen.as_deref().and_then(|l| l.rsplit(':').next()).and_then(|p| p.parse::<u16>().ok());
    let port_of = |listen: &Option<String>| listen.as_deref().and_then(|l| l.rsplit(':').next()).and_then(|p| p.parse::<u16>().ok());
    let imap_port = port_of(&c.imap.listen);
    Ok(Json(json!({
        "name": "Mailcove",
        "version": env!("CARGO_PKG_VERSION"),
        "mode": match c.mode { Mode::Local => "local", Mode::Staging => "staging" },
        "auth": {
            "enabled": c.auth_enabled(),
            "password_login": c.auth.password_login,
            "needs_setup": needs_setup,
            "oidc": state.oidc.as_ref().map(|o| json!({ "display_name": o.display_name() })),
        },
        "smtp": {
            "hostname": c.smtp.hostname,
            "port": smtp_port,
            "tls_port": smtps_port,
            "starttls": c.smtp.tls,
            "require_auth": c.smtp_require_auth(),
            "max_message_size": c.smtp.max_message_size,
        },
        "imap": {
            "enabled": imap_port.is_some(),
            "port": imap_port,
            "tls_port": if c.smtp.tls { port_of(&c.imap.tls_listen) } else { None },
            "starttls": imap_port.is_some() && c.smtp.tls,
        },
        "ui": { "default_mode": c.ui.default_mode, "docs_url": c.ui.docs_url },
        "public_url": state.public_url,
        "demo": c.demo,
    })))
}
