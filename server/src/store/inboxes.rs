use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::db::{new_id, now_ms, opt_rfc3339, to_rfc3339, Db};
use crate::error::{ApiError, ApiResult};
use crate::util::json_vec;

/// Fault injection applied to SMTP sessions delivering to an inbox.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Simulation {
    pub enabled: bool,
    /// Fixed delay added before each SMTP reply after `MAIL FROM` (milliseconds).
    pub latency_ms: u64,
    /// Random extra delay, 0..=jitter (milliseconds).
    pub latency_jitter_ms: u64,
    /// Percentage (0-100) of messages rejected at the end of `DATA`.
    pub reject_rate: u8,
    /// SMTP code used for rejections, e.g. 451 (temporary) or 550 / 552 / 554 (permanent).
    pub reject_code: u16,
    pub reject_message: String,
    /// Percentage (0-100) of sessions dropped right after `DATA` without a reply.
    pub disconnect_rate: u8,
    /// Accepted messages per rolling hour before answering 452 (0 = unlimited).
    pub quota_per_hour: u32,
    /// Maximum message size in bytes for this inbox (0 = server default).
    pub max_size: u64,
    /// Recipient globs permanently rejected at `RCPT TO` (550).
    pub reject_recipients: Vec<String>,
    /// Recipient globs temporarily rejected at `RCPT TO` (450).
    pub tempfail_recipients: Vec<String>,
}

impl Simulation {
    pub fn validate(&self) -> ApiResult<()> {
        if self.reject_rate > 100 || self.disconnect_rate > 100 {
            return Err(ApiError::validation("rates are percentages between 0 and 100"));
        }
        if self.reject_code != 0 && !(400..600).contains(&self.reject_code) {
            return Err(ApiError::validation("reject_code must be a 4xx or 5xx SMTP code"));
        }
        if self.latency_ms > 120_000 || self.latency_jitter_ms > 120_000 {
            return Err(ApiError::validation("latency is limited to 120 seconds"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct InboxRow {
    pub id: String,
    pub project_id: String,
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub smtp_username: Option<String>,
    pub smtp_password_hash: Option<String>,
    pub recipient_patterns: String,
    pub simulation: String,
    pub expires_at: Option<i64>,
    pub created_at: i64,
}

impl InboxRow {
    pub fn simulation(&self) -> Simulation {
        serde_json::from_str(&self.simulation).unwrap_or_default()
    }
    pub fn patterns(&self) -> Vec<String> {
        json_vec(&self.recipient_patterns)
    }
}

#[derive(Debug, Serialize)]
pub struct Inbox {
    pub id: String,
    pub project_id: String,
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub smtp_username: Option<String>,
    pub has_smtp_password: bool,
    pub recipient_patterns: Vec<String>,
    pub simulation: Simulation,
    pub expires_at: Option<String>,
    pub created_at: String,
    pub message_count: i64,
    pub unread_count: i64,
}

pub async fn get(db: &Db, project_id: &str, id_or_slug: &str) -> ApiResult<InboxRow> {
    sqlx::query_as::<_, InboxRow>("SELECT * FROM inboxes WHERE project_id = ?1 AND (id = ?2 OR slug = ?2)")
        .bind(project_id)
        .bind(id_or_slug)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("inbox"))
}

pub async fn by_id(db: &Db, id: &str) -> ApiResult<InboxRow> {
    sqlx::query_as::<_, InboxRow>("SELECT * FROM inboxes WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("inbox"))
}

pub async fn default_for(db: &Db, project_id: &str) -> ApiResult<InboxRow> {
    sqlx::query_as::<_, InboxRow>("SELECT * FROM inboxes WHERE project_id = ? AND kind = 'default'")
        .bind(project_id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("inbox"))
}

pub async fn by_smtp_username(db: &Db, username: &str) -> ApiResult<Option<InboxRow>> {
    Ok(sqlx::query_as::<_, InboxRow>("SELECT * FROM inboxes WHERE smtp_username = ? COLLATE NOCASE")
        .bind(username)
        .fetch_optional(db)
        .await?)
}

pub async fn list(db: &Db, project_id: &str) -> ApiResult<Vec<InboxRow>> {
    Ok(sqlx::query_as::<_, InboxRow>("SELECT * FROM inboxes WHERE project_id = ? ORDER BY kind = 'default' DESC, created_at")
        .bind(project_id)
        .fetch_all(db)
        .await?)
}

/// All inboxes having recipient patterns, optionally limited to one project.
pub async fn with_patterns(db: &Db, project_id: Option<&str>) -> ApiResult<Vec<InboxRow>> {
    Ok(sqlx::query_as::<_, InboxRow>(
        "SELECT * FROM inboxes WHERE recipient_patterns != '[]' AND (?1 IS NULL OR project_id = ?1) ORDER BY created_at DESC",
    )
    .bind(project_id)
    .fetch_all(db)
    .await?)
}

pub async fn to_dto(db: &Db, row: InboxRow) -> ApiResult<Inbox> {
    let (message_count, unread_count): (i64, i64) =
        sqlx::query_as("SELECT COUNT(*), COALESCE(SUM(is_read = 0), 0) FROM messages WHERE inbox_id = ? AND folder = 'INBOX'")
            .bind(&row.id)
            .fetch_one(db)
            .await?;
    Ok(Inbox {
        simulation: row.simulation(),
        recipient_patterns: row.patterns(),
        id: row.id,
        project_id: row.project_id,
        slug: row.slug,
        name: row.name,
        kind: row.kind,
        smtp_username: row.smtp_username,
        has_smtp_password: row.smtp_password_hash.is_some(),
        expires_at: opt_rfc3339(row.expires_at),
        created_at: to_rfc3339(row.created_at),
        message_count,
        unread_count,
    })
}

pub struct NewInbox<'a> {
    pub project_id: &'a str,
    pub slug: &'a str,
    pub name: &'a str,
    pub temporary: bool,
    pub expires_at: Option<i64>,
    pub recipient_patterns: &'a [String],
}

pub async fn create(db: &Db, n: NewInbox<'_>) -> ApiResult<InboxRow> {
    let id = new_id();
    let exists: Option<String> = sqlx::query_scalar("SELECT id FROM inboxes WHERE project_id = ? AND slug = ?")
        .bind(n.project_id)
        .bind(n.slug)
        .fetch_optional(db)
        .await?;
    if exists.is_some() {
        return Err(ApiError::conflict("inbox.slug_taken", "an inbox with this slug already exists in the project"));
    }
    sqlx::query("INSERT INTO inboxes (id, project_id, slug, name, kind, recipient_patterns, expires_at, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(&id)
        .bind(n.project_id)
        .bind(n.slug)
        .bind(n.name)
        .bind(if n.temporary { "temporary" } else { "standard" })
        .bind(serde_json::to_string(n.recipient_patterns)?)
        .bind(n.expires_at)
        .bind(now_ms())
        .execute(db)
        .await?;
    by_id(db, &id).await
}

pub async fn set_credentials(db: &Db, inbox_id: &str, username: Option<&str>, password_hash: Option<&str>) -> ApiResult<()> {
    if let Some(username) = username {
        let taken: Option<String> = sqlx::query_scalar("SELECT id FROM inboxes WHERE smtp_username = ? COLLATE NOCASE AND id != ?")
            .bind(username)
            .bind(inbox_id)
            .fetch_optional(db)
            .await?;
        if taken.is_some() {
            return Err(ApiError::conflict("inbox.username_taken", "this SMTP username is already used"));
        }
    }
    sqlx::query("UPDATE inboxes SET smtp_username = ?, smtp_password_hash = ? WHERE id = ?")
        .bind(username)
        .bind(password_hash)
        .bind(inbox_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Number of messages accepted by an inbox during the last hour (simulation quotas).
pub async fn recent_count(db: &Db, inbox_id: &str) -> ApiResult<i64> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM messages WHERE inbox_id = ? AND folder = 'INBOX' AND received_at >= ?")
        .bind(inbox_id)
        .bind(now_ms() - 3_600_000)
        .fetch_one(db)
        .await?)
}

pub fn validate_patterns(patterns: &[String]) -> ApiResult<()> {
    if patterns.len() > 50 || patterns.iter().any(|p| p.trim().is_empty() || p.len() > 254) {
        return Err(ApiError::validation("up to 50 non-empty recipient patterns are allowed"));
    }
    Ok(())
}
