use serde::Serialize;
use sqlx::FromRow;

use crate::authz::ProjectRole;
use crate::crypto;
use crate::db::{new_id, now_ms, opt_rfc3339, to_rfc3339, Db};
use crate::error::{ApiError, ApiResult};

pub const TOKEN_PREFIX: &str = "mc_";

#[derive(Debug, Clone, FromRow)]
pub struct TokenRow {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub user_id: Option<String>,
    pub project_id: Option<String>,
    pub role: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Token {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub user_id: Option<String>,
    pub project_id: Option<String>,
    pub role: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub expires_at: Option<String>,
}

impl From<TokenRow> for Token {
    fn from(t: TokenRow) -> Self {
        Token {
            id: t.id,
            name: t.name,
            prefix: t.prefix,
            user_id: t.user_id,
            project_id: t.project_id,
            role: t.role,
            created_at: to_rfc3339(t.created_at),
            last_used_at: opt_rfc3339(t.last_used_at),
            expires_at: opt_rfc3339(t.expires_at),
        }
    }
}

pub struct NewToken<'a> {
    pub name: &'a str,
    pub user_id: Option<&'a str>,
    pub project_id: Option<&'a str>,
    pub role: ProjectRole,
    pub created_by: &'a str,
    pub expires_at: Option<i64>,
}

/// Creates a token and returns it with its plaintext secret (shown once).
pub async fn create(db: &Db, n: NewToken<'_>) -> ApiResult<(Token, String)> {
    if n.name.trim().is_empty() || n.name.len() > 100 {
        return Err(ApiError::validation("token name must be 1-100 characters"));
    }
    let secret = format!("{TOKEN_PREFIX}{}", crypto::random_token(30));
    let id = new_id();
    sqlx::query(
        "INSERT INTO api_tokens (id, name, token_hash, prefix, user_id, project_id, role, created_by, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(n.name.trim())
    .bind(crypto::sha256_hex(&secret))
    .bind(&secret[..10])
    .bind(n.user_id)
    .bind(n.project_id)
    .bind(n.role.as_str())
    .bind(n.created_by)
    .bind(now_ms())
    .bind(n.expires_at)
    .execute(db)
    .await?;
    let row = sqlx::query_as::<_, TokenRow>("SELECT * FROM api_tokens WHERE id = ?").bind(&id).fetch_one(db).await?;
    Ok((row.into(), secret))
}

pub async fn find_active(db: &Db, secret: &str) -> ApiResult<Option<TokenRow>> {
    let row = sqlx::query_as::<_, TokenRow>("SELECT * FROM api_tokens WHERE token_hash = ? AND (expires_at IS NULL OR expires_at > ?)")
        .bind(crypto::sha256_hex(secret))
        .bind(now_ms())
        .fetch_optional(db)
        .await?;
    if let Some(t) = &row {
        // Avoid a write per request: refresh at most once per minute.
        if t.last_used_at.map(|l| now_ms() - l > 60_000).unwrap_or(true) {
            sqlx::query("UPDATE api_tokens SET last_used_at = ? WHERE id = ?").bind(now_ms()).bind(&t.id).execute(db).await?;
        }
    }
    Ok(row)
}

pub async fn list_for_user(db: &Db, user_id: &str) -> ApiResult<Vec<TokenRow>> {
    Ok(sqlx::query_as::<_, TokenRow>("SELECT * FROM api_tokens WHERE user_id = ? ORDER BY created_at DESC")
        .bind(user_id)
        .fetch_all(db)
        .await?)
}

pub async fn list_for_project(db: &Db, project_id: &str) -> ApiResult<Vec<TokenRow>> {
    Ok(sqlx::query_as::<_, TokenRow>("SELECT * FROM api_tokens WHERE project_id = ? AND user_id IS NULL ORDER BY created_at DESC")
        .bind(project_id)
        .fetch_all(db)
        .await?)
}

pub async fn get(db: &Db, id: &str) -> ApiResult<TokenRow> {
    sqlx::query_as::<_, TokenRow>("SELECT * FROM api_tokens WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("token"))
}

pub async fn delete(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query("DELETE FROM api_tokens WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}
