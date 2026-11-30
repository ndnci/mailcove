//! `/auth/*`: first-run setup, password login, logout, profile and OIDC.

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_extra::extract::CookieJar;
use serde::Deserialize;
use serde_json::json;

use crate::auth::{self, Auth, ClientIp};
use crate::authz::{PrincipalKind, ProjectRole};
use crate::crypto;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::store::{audit, projects, users};
use crate::util::{validate_email, validate_password};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/setup", post(setup))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me).patch(update_me))
        .route("/auth/password", post(change_password))
        .route("/auth/oidc/login", get(oidc_login))
        .route("/auth/oidc/callback", get(oidc_callback))
}

#[derive(Deserialize)]
struct SetupInput {
    email: String,
    name: Option<String>,
    password: String,
}

/// Creates the first admin. Only possible while no user exists.
async fn setup(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    Json(input): Json<SetupInput>,
) -> ApiResult<Response> {
    if !state.config.auth_enabled() {
        return Err(ApiError::bad_request("auth.disabled", "authentication is disabled on this server"));
    }
    if users::count(&state.db).await? > 0 {
        return Err(ApiError::conflict("auth.already_setup", "this server is already set up"));
    }
    validate_email(&input.email)?;
    validate_password(&input.password)?;
    let user = users::create(
        &state.db,
        users::NewUser {
            email: &input.email,
            name: input.name.as_deref().unwrap_or_default(),
            password: Some(&input.password),
            role: "admin",
            ui_mode: "advanced",
            oidc: None,
        },
    )
    .await?;
    audit::record(&state.db, &user.email, "auth.setup", &user.id, None, &ip.to_string()).await;
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let cookie = auth::create_session(&state, &user.id, ua, ip).await?;
    Ok((jar.add(cookie), Json(json!({ "user": users::User::from(user) }))).into_response())
}

#[derive(Deserialize)]
struct LoginInput {
    email: String,
    password: String,
}

async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    Json(input): Json<LoginInput>,
) -> ApiResult<Response> {
    if !state.config.auth_enabled() {
        return Err(ApiError::bad_request("auth.disabled", "authentication is disabled on this server"));
    }
    if !state.config.auth.password_login {
        return Err(ApiError::bad_request("auth.password_disabled", "password login is disabled; use single sign-on"));
    }
    if state.login_limiter.is_blocked(ip) {
        return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, "auth.rate_limited", "too many attempts, try again in a minute"));
    }
    let user = users::by_email(&state.db, &input.email).await?;
    let password = input.password.clone();
    let valid = match &user {
        Some(u) if !u.disabled => {
            let hash = u.password_hash.clone();
            tokio::task::spawn_blocking(move || hash.map(|h| crypto::verify_password(&password, &h)).unwrap_or(false))
                .await
                .unwrap_or(false)
        }
        _ => {
            let _ = tokio::task::spawn_blocking(move || crypto::dummy_verify(&password)).await;
            false
        }
    };
    let Some(user) = user.filter(|_| valid) else {
        state.login_limiter.hit(ip);
        audit::record(&state.db, input.email.trim(), "auth.login_failed", "", None, &ip.to_string()).await;
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "auth.invalid_credentials", "invalid email or password"));
    };
    state.login_limiter.reset(ip);
    audit::record(&state.db, &user.email, "auth.login", &user.id, None, &ip.to_string()).await;
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let cookie = auth::create_session(&state, &user.id, ua, ip).await?;
    Ok((jar.add(cookie), Json(json!({ "user": users::User::from(user) }))).into_response())
}

async fn logout(State(state): State<AppState>, headers: HeaderMap, jar: CookieJar) -> ApiResult<Response> {
    if !headers.contains_key(auth::CSRF_HEADER) {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "auth.csrf", "missing X-Mailcove-Request header"));
    }
    if let Some(secret) = auth::session_cookie(&headers) {
        auth::destroy_session(&state.db, &secret).await?;
    }
    let cookie = auth::build_cookie(&state, String::new(), None);
    Ok((jar.add(cookie), StatusCode::NO_CONTENT).into_response())
}

/// Current principal, their projects and preferences.
async fn me(State(state): State<AppState>, Auth(p): Auth) -> ApiResult<Json<serde_json::Value>> {
    let user = match &p.user_id {
        Some(id) => Some(users::User::from(users::by_id(&state.db, id).await?)),
        None => None,
    };
    let mut projects_out = Vec::new();
    for id in p.visible_project_ids(&state.db).await? {
        let row = projects::get(&state.db, &id).await?;
        let role = p.project_role(&state.db, &row.id).await?;
        projects_out.push(projects::to_dto(&state.db, row, role).await?);
    }
    Ok(Json(json!({
        "kind": p.kind,
        "user": user,
        "name": p.name,
        "email": p.email,
        "instance_admin": p.instance_admin && p.scope_project.is_none() && p.role_cap == ProjectRole::Admin,
        "ui_mode": user.as_ref().map(|u| u.ui_mode.clone()).unwrap_or_else(|| state.config.ui.default_mode.clone()),
        "projects": projects_out,
    })))
}

#[derive(Deserialize)]
struct MePatch {
    name: Option<String>,
    ui_mode: Option<String>,
    locale: Option<String>,
}

async fn update_me(State(state): State<AppState>, Auth(p): Auth, Json(input): Json<MePatch>) -> ApiResult<StatusCode> {
    if p.kind != PrincipalKind::Session && p.kind != PrincipalKind::UserToken {
        // Local mode keeps preferences in the browser.
        return Ok(StatusCode::NO_CONTENT);
    }
    let user_id = p.require_user()?;
    if let Some(mode) = &input.ui_mode {
        if !matches!(mode.as_str(), "simple" | "advanced") {
            return Err(ApiError::validation("ui_mode must be simple or advanced"));
        }
    }
    if let Some(name) = &input.name {
        if name.chars().count() > 100 {
            return Err(ApiError::validation("name is limited to 100 characters"));
        }
    }
    if let Some(locale) = &input.locale {
        if locale.len() > 16 || !locale.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(ApiError::validation("invalid locale"));
        }
    }
    sqlx::query("UPDATE users SET name = COALESCE(?, name), ui_mode = COALESCE(?, ui_mode), locale = COALESCE(?, locale) WHERE id = ?")
        .bind(input.name.as_deref().map(str::trim))
        .bind(&input.ui_mode)
        .bind(&input.locale)
        .bind(user_id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct PasswordInput {
    current_password: Option<String>,
    new_password: String,
}

async fn change_password(
    State(state): State<AppState>,
    Auth(p): Auth,
    ClientIp(ip): ClientIp,
    Json(input): Json<PasswordInput>,
) -> ApiResult<StatusCode> {
    if p.kind != PrincipalKind::Session {
        return Err(ApiError::forbidden());
    }
    let user = users::by_id(&state.db, p.require_user()?).await?;
    if let Some(hash) = &user.password_hash {
        let current = input.current_password.clone().unwrap_or_default();
        let hash = hash.clone();
        let ok = tokio::task::spawn_blocking(move || crypto::verify_password(&current, &hash)).await.unwrap_or(false);
        if !ok {
            return Err(ApiError::new(StatusCode::UNAUTHORIZED, "auth.invalid_credentials", "current password is incorrect"));
        }
    }
    validate_password(&input.new_password)?;
    users::set_password(&state.db, &user.id, &input.new_password).await?;
    // Sign out other sessions.
    sqlx::query("DELETE FROM sessions WHERE user_id = ? AND last_seen_at < ?")
        .bind(&user.id)
        .bind(crate::db::now_ms() - 1000)
        .execute(&state.db)
        .await?;
    audit::record(&state.db, &user.email, "auth.password_changed", &user.id, None, &ip.to_string()).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct OidcLoginQuery {
    redirect: Option<String>,
}

async fn oidc_login(State(state): State<AppState>, Query(q): Query<OidcLoginQuery>) -> ApiResult<Redirect> {
    let oidc = state.oidc.as_ref().ok_or_else(|| ApiError::not_found("OIDC provider"))?;
    let url = oidc.begin(&state.db, q.redirect.as_deref().unwrap_or("/")).await?;
    Ok(Redirect::to(&url))
}

#[derive(Deserialize)]
struct CallbackQuery {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}

async fn oidc_callback(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    Query(q): Query<CallbackQuery>,
) -> Response {
    match oidc_complete(&state, ip, &headers, q).await {
        Ok((cookie, redirect)) => (jar.add(cookie), Redirect::to(&redirect)).into_response(),
        Err(e) => {
            tracing::info!(code = e.code, error = %e.message, "OIDC login failed");
            Redirect::to(&format!("/login?error={}", e.code)).into_response()
        }
    }
}

async fn oidc_complete(
    state: &AppState,
    ip: std::net::IpAddr,
    headers: &HeaderMap,
    q: CallbackQuery,
) -> ApiResult<(axum_extra::extract::cookie::Cookie<'static>, String)> {
    let oidc = state.oidc.as_ref().ok_or_else(|| ApiError::not_found("OIDC provider"))?;
    if let Some(error) = q.error {
        return Err(ApiError::bad_request("oidc.denied", error));
    }
    let (Some(st), Some(code)) = (q.state, q.code) else {
        return Err(ApiError::bad_request("oidc.invalid_state", "missing state or code"));
    };
    let (identity, redirect) = oidc.finish(&state.db, &st, &code).await?;
    if !oidc.domain_allowed(&identity.email) {
        return Err(ApiError::forbidden());
    }
    let admin = oidc.is_admin(&identity);
    let user = match users::by_oidc(&state.db, &identity.issuer, &identity.subject).await? {
        Some(u) => u,
        None => match users::by_email(&state.db, &identity.email).await? {
            // Link an existing account only when the provider vouches for the email.
            Some(u) if identity.email_verified => {
                sqlx::query("UPDATE users SET oidc_issuer = ?, oidc_subject = ? WHERE id = ?")
                    .bind(&identity.issuer)
                    .bind(&identity.subject)
                    .bind(&u.id)
                    .execute(&state.db)
                    .await?;
                users::by_id(&state.db, &u.id).await?
            }
            Some(_) => return Err(ApiError::bad_request("oidc.unverified_email", "email not verified by the identity provider")),
            None if oidc.config().auto_create_users || admin => {
                users::create(
                    &state.db,
                    users::NewUser {
                        email: &identity.email,
                        name: &identity.name,
                        password: None,
                        role: if admin { "admin" } else { "member" },
                        ui_mode: &state.config.ui.default_mode,
                        oidc: Some((&identity.issuer, &identity.subject)),
                    },
                )
                .await?
            }
            None => return Err(ApiError::new(StatusCode::FORBIDDEN, "oidc.not_invited", "no Mailcove account exists for this identity")),
        },
    };
    if user.disabled {
        return Err(ApiError::forbidden());
    }
    if admin && user.role != "admin" {
        sqlx::query("UPDATE users SET role = 'admin' WHERE id = ?").bind(&user.id).execute(&state.db).await?;
    }
    audit::record(&state.db, &user.email, "auth.login_oidc", &user.id, None, &ip.to_string()).await;
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let cookie = auth::create_session(state, &user.id, ua, ip).await?;
    Ok((cookie, redirect))
}
