use serde::Serialize;
use sqlx::FromRow;

use crate::crypto;
use crate::db::{new_id, now_ms, to_rfc3339, Db};
use crate::error::{ApiError, ApiResult};

#[derive(Debug, FromRow)]
pub struct ShareRow {
    pub id: String,
    pub message_id: String,
    pub created_by: Option<String>,
    pub created_at: i64,
    pub expires_at: i64,
}

#[derive(Debug, Serialize)]
pub struct Share {
    pub id: String,
    pub message_id: String,
    pub created_by: Option<String>,
    pub created_at: String,
    pub expires_at: String,
}

impl From<ShareRow> for Share {
    fn from(s: ShareRow) -> Self {
        Share {
            id: s.id,
            message_id: s.message_id,
            created_by: s.created_by,
            created_at: to_rfc3339(s.created_at),
            expires_at: to_rfc3339(s.expires_at),
        }
    }
}

/// Longest lifetime of a share link.
pub const MAX_TTL_HOURS: i64 = 24 * 30;

pub async fn create(db: &Db, message_id: &str, created_by: &str, ttl_hours: i64) -> ApiResult<(Share, String)> {
    if !(1..=MAX_TTL_HOURS).contains(&ttl_hours) {
        return Err(ApiError::validation(format!("expiry must be between 1 and {MAX_TTL_HOURS} hours")));
    }
    let token = crypto::random_token(24);
    let id = new_id();
    let now = now_ms();
    sqlx::query("INSERT INTO share_links (id, message_id, token_hash, created_by, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(&id)
        .bind(message_id)
        .bind(crypto::sha256_hex(&token))
        .bind(created_by)
        .bind(now)
        .bind(now + ttl_hours * 3_600_000)
        .execute(db)
        .await?;
    let row = sqlx::query_as::<_, ShareRow>("SELECT * FROM share_links WHERE id = ?").bind(&id).fetch_one(db).await?;
    Ok((row.into(), token))
}

/// Resolves a share token to its message id when it has not expired.
pub async fn resolve(db: &Db, token: &str) -> ApiResult<String> {
    sqlx::query_scalar("SELECT message_id FROM share_links WHERE token_hash = ? AND expires_at > ?")
        .bind(crypto::sha256_hex(token))
        .bind(now_ms())
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::new(axum::http::StatusCode::NOT_FOUND, "share.expired", "this link is invalid or has expired"))
}

pub async fn list_for_message(db: &Db, message_id: &str) -> ApiResult<Vec<Share>> {
    let rows = sqlx::query_as::<_, ShareRow>("SELECT * FROM share_links WHERE message_id = ? AND expires_at > ? ORDER BY created_at DESC")
        .bind(message_id)
        .bind(now_ms())
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(Share::from).collect())
}

pub async fn revoke(db: &Db, message_id: &str, id: &str) -> ApiResult<()> {
    let done = sqlx::query("DELETE FROM share_links WHERE id = ? AND message_id = ?").bind(id).bind(message_id).execute(db).await?;
    if done.rows_affected() == 0 {
        return Err(ApiError::not_found("share link"));
    }
    Ok(())
}

pub async fn purge_expired(db: &Db) -> ApiResult<u64> {
    Ok(sqlx::query("DELETE FROM share_links WHERE expires_at <= ?").bind(now_ms()).execute(db).await?.rows_affected())
}
