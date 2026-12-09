use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::db::{new_id, now_ms, opt_rfc3339, to_rfc3339, Db};
use crate::error::{ApiError, ApiResult};
use crate::store::messages::Summary;
use crate::util::glob_match;

/// Which messages trigger a webhook. Empty criteria match everything.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WebhookFilter {
    /// Glob on any recipient (header or envelope), e.g. `*@ci-42.test`.
    pub to: Option<String>,
    /// Glob on the sender address.
    pub from: Option<String>,
    /// Case-insensitive substring of the subject.
    pub subject_contains: Option<String>,
    /// Message must carry all these tags.
    pub tags: Vec<String>,
}

impl WebhookFilter {
    pub fn matches(&self, m: &Summary) -> bool {
        if let Some(pattern) = self.to.as_deref().filter(|p| !p.is_empty()) {
            let any =
                m.to.iter()
                    .chain(&m.cc)
                    .chain(&m.bcc)
                    .map(|a| a.address.as_str())
                    .chain(m.envelope_to.iter().map(String::as_str))
                    .any(|a| glob_match(pattern, a));
            if !any {
                return false;
            }
        }
        if let Some(pattern) = self.from.as_deref().filter(|p| !p.is_empty()) {
            let from = m.from.as_ref().map(|f| f.address.as_str()).unwrap_or(&m.envelope_from);
            if !glob_match(pattern, from) && !glob_match(pattern, &m.envelope_from) {
                return false;
            }
        }
        if let Some(needle) = self.subject_contains.as_deref().filter(|p| !p.is_empty()) {
            if !m.subject.to_lowercase().contains(&needle.to_lowercase()) {
                return false;
            }
        }
        self.tags.iter().all(|t| m.tags.contains(t))
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct WebhookRow {
    pub id: String,
    pub project_id: String,
    pub inbox_id: Option<String>,
    pub name: String,
    pub url: String,
    pub secret: String,
    pub filter: String,
    pub batch_size: i64,
    pub batch_window_ms: i64,
    pub include_raw: bool,
    pub include_attachments: bool,
    pub enabled: bool,
    pub created_at: i64,
}

impl WebhookRow {
    pub fn filter(&self) -> WebhookFilter {
        serde_json::from_str(&self.filter).unwrap_or_default()
    }
}

#[derive(Debug, Serialize)]
pub struct Webhook {
    pub id: String,
    pub project_id: String,
    pub inbox_id: Option<String>,
    pub name: String,
    pub url: String,
    /// Signing secret (visible to project admins so they can configure receivers).
    pub secret: String,
    pub filter: WebhookFilter,
    pub batch_size: i64,
    pub batch_window_ms: i64,
    pub include_raw: bool,
    pub include_attachments: bool,
    pub enabled: bool,
    pub created_at: String,
}

impl From<WebhookRow> for Webhook {
    fn from(w: WebhookRow) -> Self {
        Webhook {
            filter: w.filter(),
            id: w.id,
            project_id: w.project_id,
            inbox_id: w.inbox_id,
            name: w.name,
            url: w.url,
            secret: w.secret,
            batch_size: w.batch_size,
            batch_window_ms: w.batch_window_ms,
            include_raw: w.include_raw,
            include_attachments: w.include_attachments,
            enabled: w.enabled,
            created_at: to_rfc3339(w.created_at),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebhookInput {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub inbox_id: Option<String>,
    #[serde(default)]
    pub filter: WebhookFilter,
    #[serde(default = "one")]
    pub batch_size: i64,
    #[serde(default)]
    pub batch_window_ms: i64,
    #[serde(default)]
    pub include_raw: bool,
    #[serde(default = "yes")]
    pub include_attachments: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn one() -> i64 {
    1
}
fn yes() -> bool {
    true
}

impl WebhookInput {
    pub fn validate(&self) -> ApiResult<()> {
        crate::util::validate_name(&self.name)?;
        let url = url::Url::parse(&self.url).map_err(|_| ApiError::validation("invalid webhook URL"))?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(ApiError::validation("webhook URL must be http(s)"));
        }
        if !(1..=100).contains(&self.batch_size) {
            return Err(ApiError::validation("batch_size must be between 1 and 100"));
        }
        if !(0..=600_000).contains(&self.batch_window_ms) {
            return Err(ApiError::validation("batch_window_ms must be between 0 and 600000"));
        }
        Ok(())
    }
}

pub async fn list(db: &Db, project_id: &str) -> ApiResult<Vec<WebhookRow>> {
    Ok(sqlx::query_as::<_, WebhookRow>("SELECT * FROM webhooks WHERE project_id = ? ORDER BY created_at")
        .bind(project_id)
        .fetch_all(db)
        .await?)
}

pub async fn enabled_for_project(db: &Db, project_id: &str) -> ApiResult<Vec<WebhookRow>> {
    Ok(sqlx::query_as::<_, WebhookRow>("SELECT * FROM webhooks WHERE project_id = ? AND enabled = 1")
        .bind(project_id)
        .fetch_all(db)
        .await?)
}

pub async fn get(db: &Db, project_id: &str, id: &str) -> ApiResult<WebhookRow> {
    sqlx::query_as::<_, WebhookRow>("SELECT * FROM webhooks WHERE id = ? AND project_id = ?")
        .bind(id)
        .bind(project_id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("webhook"))
}

pub async fn by_id(db: &Db, id: &str) -> ApiResult<Option<WebhookRow>> {
    Ok(sqlx::query_as::<_, WebhookRow>("SELECT * FROM webhooks WHERE id = ?").bind(id).fetch_optional(db).await?)
}

pub async fn create(db: &Db, project_id: &str, input: &WebhookInput, secret: &str) -> ApiResult<WebhookRow> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO webhooks (id, project_id, inbox_id, name, url, secret, filter, batch_size, batch_window_ms, include_raw, include_attachments, enabled, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(project_id)
    .bind(&input.inbox_id)
    .bind(input.name.trim())
    .bind(&input.url)
    .bind(secret)
    .bind(serde_json::to_string(&input.filter)?)
    .bind(input.batch_size)
    .bind(input.batch_window_ms)
    .bind(input.include_raw)
    .bind(input.include_attachments)
    .bind(input.enabled)
    .bind(now_ms())
    .execute(db)
    .await?;
    get(db, project_id, &id).await
}

pub async fn update(db: &Db, project_id: &str, id: &str, input: &WebhookInput) -> ApiResult<WebhookRow> {
    sqlx::query(
        "UPDATE webhooks SET inbox_id = ?, name = ?, url = ?, filter = ?, batch_size = ?, batch_window_ms = ?, include_raw = ?, include_attachments = ?, enabled = ? \
         WHERE id = ? AND project_id = ?",
    )
    .bind(&input.inbox_id)
    .bind(input.name.trim())
    .bind(&input.url)
    .bind(serde_json::to_string(&input.filter)?)
    .bind(input.batch_size)
    .bind(input.batch_window_ms)
    .bind(input.include_raw)
    .bind(input.include_attachments)
    .bind(input.enabled)
    .bind(id)
    .bind(project_id)
    .execute(db)
    .await?;
    get(db, project_id, id).await
}

pub async fn rotate_secret(db: &Db, id: &str, secret: &str) -> ApiResult<()> {
    sqlx::query("UPDATE webhooks SET secret = ? WHERE id = ?").bind(secret).bind(id).execute(db).await?;
    Ok(())
}

pub async fn delete(db: &Db, project_id: &str, id: &str) -> ApiResult<()> {
    sqlx::query("DELETE FROM webhooks WHERE id = ? AND project_id = ?").bind(id).bind(project_id).execute(db).await?;
    Ok(())
}

#[derive(Debug, Clone, FromRow)]
pub struct DeliveryRow {
    pub id: String,
    pub webhook_id: String,
    pub event: String,
    pub message_ids: String,
    pub status: String,
    pub attempts: i64,
    pub response_status: Option<i64>,
    pub error: Option<String>,
    pub duration_ms: Option<i64>,
    pub created_at: i64,
    pub next_attempt_at: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Delivery {
    pub id: String,
    pub webhook_id: String,
    pub event: String,
    pub message_ids: Vec<String>,
    pub status: String,
    pub attempts: i64,
    pub response_status: Option<i64>,
    pub error: Option<String>,
    pub duration_ms: Option<i64>,
    pub created_at: String,
    pub next_attempt_at: Option<String>,
}

impl From<DeliveryRow> for Delivery {
    fn from(d: DeliveryRow) -> Self {
        Delivery {
            message_ids: serde_json::from_str(&d.message_ids).unwrap_or_default(),
            id: d.id,
            webhook_id: d.webhook_id,
            event: d.event,
            status: d.status,
            attempts: d.attempts,
            response_status: d.response_status,
            error: d.error,
            duration_ms: d.duration_ms,
            created_at: to_rfc3339(d.created_at),
            next_attempt_at: opt_rfc3339(d.next_attempt_at),
        }
    }
}

pub async fn enqueue(db: &Db, webhook_id: &str, event: &str, message_ids: &[String]) -> ApiResult<String> {
    let id = new_id();
    let now = now_ms();
    sqlx::query("INSERT INTO webhook_deliveries (id, webhook_id, event, message_ids, status, created_at, next_attempt_at) VALUES (?, ?, ?, ?, 'pending', ?, ?)")
        .bind(&id)
        .bind(webhook_id)
        .bind(event)
        .bind(serde_json::to_string(message_ids)?)
        .bind(now)
        .bind(now)
        .execute(db)
        .await?;
    Ok(id)
}

/// Claims due deliveries by pushing their next attempt into the future while they run.
pub async fn claim_due(db: &Db, limit: i64) -> ApiResult<Vec<DeliveryRow>> {
    let now = now_ms();
    let rows = sqlx::query_as::<_, DeliveryRow>(
        "UPDATE webhook_deliveries SET next_attempt_at = ?1 WHERE id IN \
         (SELECT id FROM webhook_deliveries WHERE status = 'pending' AND next_attempt_at <= ?2 ORDER BY next_attempt_at LIMIT ?3) RETURNING *",
    )
    .bind(now + 300_000)
    .bind(now)
    .bind(limit)
    .fetch_all(db)
    .await?;
    Ok(rows)
}

#[allow(clippy::too_many_arguments)]
pub async fn finish(
    db: &Db,
    id: &str,
    status: &str,
    attempts: i64,
    response_status: Option<i64>,
    error: Option<&str>,
    duration_ms: i64,
    next_attempt_at: Option<i64>,
) -> ApiResult<()> {
    sqlx::query(
        "UPDATE webhook_deliveries SET status = ?, attempts = ?, response_status = ?, error = ?, duration_ms = ?, next_attempt_at = ? WHERE id = ?",
    )
    .bind(status)
    .bind(attempts)
    .bind(response_status)
    .bind(error)
    .bind(duration_ms)
    .bind(next_attempt_at)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn deliveries(db: &Db, webhook_id: &str, limit: i64) -> ApiResult<Vec<Delivery>> {
    let rows = sqlx::query_as::<_, DeliveryRow>("SELECT * FROM webhook_deliveries WHERE webhook_id = ? ORDER BY created_at DESC LIMIT ?")
        .bind(webhook_id)
        .bind(limit.clamp(1, 200))
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(Delivery::from).collect())
}

pub async fn get_delivery(db: &Db, webhook_id: &str, id: &str) -> ApiResult<DeliveryRow> {
    sqlx::query_as::<_, DeliveryRow>("SELECT * FROM webhook_deliveries WHERE id = ? AND webhook_id = ?")
        .bind(id)
        .bind(webhook_id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("delivery"))
}

pub async fn retry(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query("UPDATE webhook_deliveries SET status = 'pending', next_attempt_at = ? WHERE id = ?")
        .bind(now_ms())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Keeps delivery history bounded.
pub async fn prune_deliveries(db: &Db, keep_days: i64) -> ApiResult<u64> {
    Ok(sqlx::query("DELETE FROM webhook_deliveries WHERE status != 'pending' AND created_at < ?")
        .bind(now_ms() - keep_days * 86_400_000)
        .execute(db)
        .await?
        .rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::parse::EmailAddress;

    fn summary(to: &str, subject: &str) -> Summary {
        Summary {
            id: "1".into(),
            project_id: "p".into(),
            inbox_id: "i".into(),
            message_id: String::new(),
            subject: subject.into(),
            from: Some(EmailAddress { name: String::new(), address: "app@example.com".into() }),
            to: vec![EmailAddress { name: String::new(), address: to.into() }],
            cc: vec![],
            bcc: vec![],
            envelope_from: "app@example.com".into(),
            envelope_to: vec![],
            snippet: String::new(),
            size: 0,
            attachment_count: 0,
            has_html: false,
            is_read: false,
            is_starred: false,
            tags: vec!["signup".into()],
            sent_at: None,
            received_at: String::new(),
            folder: "INBOX".into(),
            uid: 1,
        }
    }

    #[test]
    fn filter_matching() {
        let m = summary("bob@ci-42.test", "Welcome Bob");
        assert!(WebhookFilter::default().matches(&m));
        assert!(WebhookFilter { to: Some("*@ci-42.test".into()), ..Default::default() }.matches(&m));
        assert!(!WebhookFilter { to: Some("*@ci-43.test".into()), ..Default::default() }.matches(&m));
        assert!(WebhookFilter { subject_contains: Some("welcome".into()), tags: vec!["signup".into()], ..Default::default() }.matches(&m));
        assert!(!WebhookFilter { from: Some("*@other.io".into()), ..Default::default() }.matches(&m));
    }
}
