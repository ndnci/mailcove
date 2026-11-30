//! Authentication: browser sessions (HttpOnly cookie), API tokens (Bearer) and OIDC.
//!
//! CSRF: cookie-authenticated requests with an unsafe method must carry the
//! `X-Mailcove-Request` header, which cross-site forms cannot set and cross-origin scripts can
//! only send after a CORS preflight that Mailcove never approves. Cookies are also
//! `SameSite=Lax`.

pub mod oidc;

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, Method};
use axum_extra::extract::cookie::{Cookie, SameSite};

use crate::authz::{Principal, PrincipalKind, ProjectRole};
use crate::crypto;
use crate::db::{now_ms, Db};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::store::{tokens, users};

pub const SESSION_COOKIE: &str = "mailcove_session";
pub const CSRF_HEADER: &str = "x-mailcove-request";

/// Authenticated caller. Use `Option<Auth>`-free handlers: this extractor rejects with 401.
pub struct Auth(pub Principal);

/// Caller IP, honouring `X-Forwarded-For` when `http.trust_proxy` is set.
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        Ok(ClientIp(client_ip(parts, state)))
    }
}

pub fn client_ip(parts: &Parts, state: &AppState) -> IpAddr {
    if state.config.http.trust_proxy {
        if let Some(ip) = parts
            .headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.trim().parse().ok())
        {
            return ip;
        }
    }
    parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip()).unwrap_or(IpAddr::from([127, 0, 0, 1]))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .map(str::trim)
}

pub fn session_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| Cookie::parse(c.trim().to_string()).ok())
        .find(|c| c.name() == SESSION_COOKIE)
        .map(|c| c.value().to_string())
}

impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        if !state.config.auth_enabled() {
            return Ok(Auth(Principal::local()));
        }
        if let Some(secret) = bearer(&parts.headers) {
            return token_principal(&state.db, secret).await.map(Auth);
        }
        let Some(session) = session_cookie(&parts.headers) else { return Err(ApiError::unauthorized()) };
        let principal = session_principal(state, &session).await?;
        let safe = matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS);
        if !safe && !parts.headers.contains_key(CSRF_HEADER) {
            return Err(ApiError::new(axum::http::StatusCode::FORBIDDEN, "auth.csrf", "missing X-Mailcove-Request header"));
        }
        Ok(Auth(principal))
    }
}

pub async fn token_principal(db: &Db, secret: &str) -> ApiResult<Principal> {
    let token = tokens::find_active(db, secret)
        .await?
        .ok_or_else(|| ApiError::new(axum::http::StatusCode::UNAUTHORIZED, "auth.invalid_token", "invalid or expired API token"))?;
    let role = ProjectRole::parse(&token.role).unwrap_or(ProjectRole::Viewer);
    match &token.user_id {
        Some(user_id) => {
            let user = users::by_id(db, user_id).await.map_err(|_| ApiError::unauthorized())?;
            if user.disabled {
                return Err(ApiError::unauthorized());
            }
            Ok(Principal {
                kind: PrincipalKind::UserToken,
                user_id: Some(user.id),
                email: user.email,
                name: user.name,
                instance_admin: user.role == "admin",
                scope_project: token.project_id.clone(),
                role_cap: role,
                token_id: Some(token.id),
            })
        }
        None => Ok(Principal {
            kind: PrincipalKind::ProjectToken,
            user_id: None,
            email: format!("token:{}", token.prefix),
            name: token.name.clone(),
            instance_admin: false,
            scope_project: token.project_id.clone(),
            role_cap: role,
            token_id: Some(token.id),
        }),
    }
}

async fn session_principal(state: &AppState, secret: &str) -> ApiResult<Principal> {
    let hash = crypto::sha256_hex(secret);
    let now = now_ms();
    let row: Option<(String, i64, i64)> = sqlx::query_as("SELECT user_id, expires_at, last_seen_at FROM sessions WHERE token_hash = ?")
        .bind(&hash)
        .fetch_optional(&state.db)
        .await?;
    let Some((user_id, expires_at, last_seen)) = row else { return Err(ApiError::unauthorized()) };
    if expires_at <= now {
        return Err(ApiError::new(axum::http::StatusCode::UNAUTHORIZED, "auth.session_expired", "session expired"));
    }
    let user = users::by_id(&state.db, &user_id).await.map_err(|_| ApiError::unauthorized())?;
    if user.disabled {
        return Err(ApiError::unauthorized());
    }
    // Sliding expiration, refreshed at most every 5 minutes.
    if now - last_seen > 300_000 {
        let ttl = state.config.auth.session_ttl_hours as i64 * 3_600_000;
        sqlx::query("UPDATE sessions SET last_seen_at = ?, expires_at = ? WHERE token_hash = ?")
            .bind(now)
            .bind(now + ttl)
            .bind(&hash)
            .execute(&state.db)
            .await?;
    }
    Ok(Principal {
        kind: PrincipalKind::Session,
        user_id: Some(user.id),
        email: user.email,
        name: user.name,
        instance_admin: user.role == "admin",
        scope_project: None,
        role_cap: ProjectRole::Admin,
        token_id: None,
    })
}

/// Creates a session and returns the cookie to set.
pub async fn create_session(state: &AppState, user_id: &str, user_agent: &str, ip: IpAddr) -> ApiResult<Cookie<'static>> {
    let secret = crypto::random_token(32);
    let now = now_ms();
    let ttl_hours = state.config.auth.session_ttl_hours.max(1) as i64;
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at, last_seen_at, user_agent, ip) VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(crypto::sha256_hex(&secret))
    .bind(user_id)
    .bind(now)
    .bind(now + ttl_hours * 3_600_000)
    .bind(now)
    .bind(user_agent.chars().take(255).collect::<String>())
    .bind(ip.to_string())
    .execute(&state.db)
    .await?;
    users::touch_login(&state.db, user_id).await?;
    Ok(build_cookie(state, secret, Some(ttl_hours)))
}

pub fn build_cookie(state: &AppState, value: String, ttl_hours: Option<i64>) -> Cookie<'static> {
    let mut cookie = Cookie::build((SESSION_COOKIE, value))
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(state.config.secure_cookies())
        .path("/")
        .build();
    match ttl_hours {
        Some(h) => cookie.set_max_age(time_duration(h * 3600)),
        None => cookie.set_max_age(time_duration(0)),
    }
    cookie
}

fn time_duration(secs: i64) -> time::Duration {
    time::Duration::seconds(secs)
}

pub async fn destroy_session(db: &Db, secret: &str) -> ApiResult<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?").bind(crypto::sha256_hex(secret)).execute(db).await?;
    Ok(())
}

pub async fn destroy_user_sessions(db: &Db, user_id: &str) -> ApiResult<()> {
    sqlx::query("DELETE FROM sessions WHERE user_id = ?").bind(user_id).execute(db).await?;
    Ok(())
}
