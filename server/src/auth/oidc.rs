//! OpenID Connect sign-in (authorization code flow with PKCE and nonce).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use openidconnect::core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata};
use openidconnect::{
    AuthorizationCode, ClientId, ClientSecret, CsrfToken, IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope,
    TokenResponse,
};

use crate::config::OidcConfig;
use crate::db::{now_ms, Db};
use crate::error::{ApiError, ApiResult};

/// Builds a configured client; the concrete type carries many type-state parameters, so it is
/// only ever built and used locally.
macro_rules! oidc_client {
    ($self:ident) => {{
        let secret = (!$self.config.client_secret.is_empty()).then(|| ClientSecret::new($self.config.client_secret.clone()));
        let redirect = RedirectUrl::new($self.redirect_url.clone()).map_err(ApiError::internal)?;
        CoreClient::from_provider_metadata($self.metadata.clone(), ClientId::new($self.config.client_id.clone()), secret)
            .set_redirect_uri(redirect)
    }};
}

pub struct Oidc {
    config: OidcConfig,
    metadata: CoreProviderMetadata,
    redirect_url: String,
    http: openidconnect::reqwest::Client,
}

/// Identity returned by the provider after a successful login.
pub struct Identity {
    pub issuer: String,
    pub subject: String,
    pub email: String,
    pub email_verified: bool,
    pub name: String,
    pub groups: Vec<String>,
}

impl Oidc {
    pub async fn discover(config: &OidcConfig, public_url: &str) -> anyhow::Result<Self> {
        let http = openidconnect::reqwest::Client::builder().redirect(openidconnect::reqwest::redirect::Policy::none()).build()?;
        let metadata = CoreProviderMetadata::discover_async(IssuerUrl::new(config.issuer_url.clone())?, &http)
            .await
            .map_err(|e| anyhow::anyhow!("OIDC discovery failed for {}: {e}", config.issuer_url))?;
        Ok(Self { config: config.clone(), metadata, redirect_url: format!("{public_url}/api/v1/auth/oidc/callback"), http })
    }

    pub fn display_name(&self) -> &str {
        if self.config.display_name.is_empty() {
            "SSO"
        } else {
            &self.config.display_name
        }
    }

    pub fn config(&self) -> &OidcConfig {
        &self.config
    }

    /// Builds the provider authorization URL and stores the state/nonce/PKCE verifier.
    pub async fn begin(&self, db: &Db, redirect_to: &str) -> ApiResult<String> {
        let client = oidc_client!(self);
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let mut request = client.authorize_url(CoreAuthenticationFlow::AuthorizationCode, CsrfToken::new_random, Nonce::new_random);
        let scopes =
            if self.config.scopes.is_empty() { vec!["email".to_string(), "profile".to_string()] } else { self.config.scopes.clone() };
        for scope in scopes.into_iter().filter(|s| s != "openid") {
            request = request.add_scope(Scope::new(scope));
        }
        let (url, state, nonce) = request.set_pkce_challenge(challenge).url();
        let redirect_to = if redirect_to.starts_with('/') && !redirect_to.starts_with("//") { redirect_to } else { "/" };
        sqlx::query("INSERT INTO oidc_states (state, nonce, pkce_verifier, redirect_to, created_at) VALUES (?, ?, ?, ?, ?)")
            .bind(state.secret())
            .bind(nonce.secret())
            .bind(verifier.secret())
            .bind(redirect_to)
            .bind(now_ms())
            .execute(db)
            .await?;
        Ok(url.to_string())
    }

    /// Exchanges the authorization code and validates the ID token. Returns the identity and
    /// the local path to redirect to.
    pub async fn finish(&self, db: &Db, state: &str, code: &str) -> ApiResult<(Identity, String)> {
        let row: Option<(String, String, String, i64)> =
            sqlx::query_as("DELETE FROM oidc_states WHERE state = ? RETURNING nonce, pkce_verifier, redirect_to, created_at")
                .bind(state)
                .fetch_optional(db)
                .await?;
        let Some((nonce, verifier, redirect_to, created_at)) = row else {
            return Err(ApiError::bad_request("oidc.invalid_state", "invalid or expired login attempt"));
        };
        if now_ms() - created_at > 600_000 {
            return Err(ApiError::bad_request("oidc.invalid_state", "invalid or expired login attempt"));
        }
        let client = oidc_client!(self);
        let token = client
            .exchange_code(AuthorizationCode::new(code.to_string()))
            .map_err(|e| ApiError::bad_request("oidc.failed", e.to_string()))?
            .set_pkce_verifier(PkceCodeVerifier::new(verifier))
            .request_async(&self.http)
            .await
            .map_err(|e| ApiError::bad_request("oidc.failed", format!("token exchange failed: {e}")))?;
        let id_token = token.id_token().ok_or_else(|| ApiError::bad_request("oidc.failed", "provider returned no ID token"))?;
        let claims = id_token
            .claims(&client.id_token_verifier(), &Nonce::new(nonce))
            .map_err(|e| ApiError::bad_request("oidc.failed", format!("invalid ID token: {e}")))?;
        let email = claims
            .email()
            .map(|e| e.as_str().to_string())
            .ok_or_else(|| ApiError::bad_request("oidc.no_email", "the identity provider did not return an email"))?;
        let name = claims.name().and_then(|n| n.get(None)).map(|n| n.as_str().to_string()).unwrap_or_default();
        let groups = self.groups(&id_token.to_string());
        Ok((
            Identity {
                issuer: claims.issuer().as_str().to_string(),
                subject: claims.subject().as_str().to_string(),
                email,
                email_verified: claims.email_verified().unwrap_or(true),
                name,
                groups,
            },
            redirect_to,
        ))
    }

    /// Reads the configured groups claim from the (already verified) ID token payload.
    fn groups(&self, jwt: &str) -> Vec<String> {
        let Some(claim) = &self.config.groups_claim else { return vec![] };
        let payload = jwt.split('.').nth(1).and_then(|p| URL_SAFE_NO_PAD.decode(p).ok());
        let json: Option<serde_json::Value> = payload.and_then(|p| serde_json::from_slice(&p).ok());
        match json.as_ref().and_then(|j| j.get(claim)) {
            Some(serde_json::Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
            Some(serde_json::Value::String(s)) => s.split(',').map(|g| g.trim().to_string()).collect(),
            _ => vec![],
        }
    }

    pub fn is_admin(&self, identity: &Identity) -> bool {
        self.config.admin_emails.iter().any(|e| e.eq_ignore_ascii_case(&identity.email))
            || self.config.admin_group.as_ref().map(|g| identity.groups.contains(g)).unwrap_or(false)
    }

    pub fn domain_allowed(&self, email: &str) -> bool {
        if self.config.allowed_domains.is_empty() {
            return true;
        }
        let domain = email.rsplit('@').next().unwrap_or_default();
        self.config.allowed_domains.iter().any(|d| d.eq_ignore_ascii_case(domain))
    }
}
