use serde::Serialize;
use sqlx::FromRow;

use crate::crypto;
use crate::db::{new_id, now_ms, opt_rfc3339, to_rfc3339, Db};
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone, FromRow)]
pub struct UserRow {
    pub id: String,
    pub email: String,
    pub name: String,
    pub password_hash: Option<String>,
    pub role: String,
    pub oidc_subject: Option<String>,
    pub disabled: bool,
    pub ui_mode: String,
    pub locale: String,
    pub created_at: i64,
    pub last_login_at: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: String,
    pub role: String,
    pub disabled: bool,
    pub has_password: bool,
    pub sso: bool,
    pub ui_mode: String,
    pub locale: String,
    pub created_at: String,
    pub last_login_at: Option<String>,
}

impl From<UserRow> for User {
    fn from(u: UserRow) -> Self {
        User {
            has_password: u.password_hash.is_some(),
            sso: u.oidc_subject.is_some(),
            id: u.id,
            email: u.email,
            name: u.name,
            role: u.role,
            disabled: u.disabled,
            ui_mode: u.ui_mode,
            locale: u.locale,
            created_at: to_rfc3339(u.created_at),
            last_login_at: opt_rfc3339(u.last_login_at),
        }
    }
}

pub async fn count(db: &Db) -> ApiResult<i64> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM users").fetch_one(db).await?)
}

pub async fn by_id(db: &Db, id: &str) -> ApiResult<UserRow> {
    sqlx::query_as::<_, UserRow>("SELECT * FROM users WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("user"))
}

pub async fn by_email(db: &Db, email: &str) -> ApiResult<Option<UserRow>> {
    Ok(sqlx::query_as::<_, UserRow>("SELECT * FROM users WHERE email = ?").bind(email.trim()).fetch_optional(db).await?)
}

pub async fn by_oidc(db: &Db, issuer: &str, subject: &str) -> ApiResult<Option<UserRow>> {
    Ok(sqlx::query_as::<_, UserRow>("SELECT * FROM users WHERE oidc_issuer = ? AND oidc_subject = ?")
        .bind(issuer)
        .bind(subject)
        .fetch_optional(db)
        .await?)
}

pub async fn list(db: &Db) -> ApiResult<Vec<UserRow>> {
    Ok(sqlx::query_as::<_, UserRow>("SELECT * FROM users ORDER BY email").fetch_all(db).await?)
}

pub struct NewUser<'a> {
    pub email: &'a str,
    pub name: &'a str,
    pub password: Option<&'a str>,
    pub role: &'a str,
    pub ui_mode: &'a str,
    pub oidc: Option<(&'a str, &'a str)>,
}

pub async fn create(db: &Db, n: NewUser<'_>) -> ApiResult<UserRow> {
    if by_email(db, n.email).await?.is_some() {
        return Err(ApiError::conflict("user.email_taken", "a user with this email already exists"));
    }
    let hash = n.password.map(crypto::hash_password).transpose()?;
    let id = new_id();
    sqlx::query(
        "INSERT INTO users (id, email, name, password_hash, role, oidc_issuer, oidc_subject, ui_mode, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(n.email.trim())
    .bind(n.name.trim())
    .bind(hash)
    .bind(n.role)
    .bind(n.oidc.map(|o| o.0))
    .bind(n.oidc.map(|o| o.1))
    .bind(n.ui_mode)
    .bind(now_ms())
    .execute(db)
    .await?;
    by_id(db, &id).await
}

pub async fn set_password(db: &Db, id: &str, password: &str) -> ApiResult<()> {
    let hash = crypto::hash_password(password)?;
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?").bind(hash).bind(id).execute(db).await?;
    Ok(())
}

pub async fn touch_login(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query("UPDATE users SET last_login_at = ? WHERE id = ?").bind(now_ms()).bind(id).execute(db).await?;
    Ok(())
}

/// Number of enabled instance admins; used to prevent locking everyone out.
pub async fn active_admins(db: &Db) -> ApiResult<i64> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role = 'admin' AND disabled = 0").fetch_one(db).await?)
}
