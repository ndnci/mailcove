//! Runtime configuration: built-in defaults, then an optional TOML file, then `MAILCOVE_*`
//! environment variables (nested keys use `__`, e.g. `MAILCOVE_SMTP__LISTEN`), then CLI flags.

use std::path::PathBuf;

use figment::providers::{Env, Format, Serialized, Toml};
use figment::Figment;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Developer workstation: no login, unauthenticated SMTP accepted, simple UI.
    #[default]
    Local,
    /// Shared / staging / CI server: login required, SMTP authentication required.
    Staging,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub mode: Mode,
    /// SQLite database file, or `:memory:` for an ephemeral store.
    pub database: String,
    pub http: HttpConfig,
    pub smtp: SmtpConfig,
    pub imap: ImapConfig,
    pub auth: AuthConfig,
    pub oidc: OidcConfig,
    pub retention: RetentionConfig,
    pub webhooks: WebhookConfig,
    pub ui: UiConfig,
    pub log: LogConfig,
    /// Seed demo projects and messages on start-up.
    pub demo: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HttpConfig {
    pub listen: String,
    /// Public base URL (e.g. `https://mail.staging.example.com`). Used for share links,
    /// OIDC redirects and webhook payload links. Defaults to `http://<listen>`.
    pub public_url: Option<String>,
    /// Trust `X-Forwarded-For` / `X-Forwarded-Proto` from a reverse proxy.
    pub trust_proxy: bool,
    /// Extra origins allowed to call the API with cookies (the UI origin is always allowed).
    pub allowed_origins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SmtpConfig {
    pub listen: String,
    /// Optional implicit-TLS listener (SMTPS, usually port 465).
    pub tls_listen: Option<String>,
    pub hostname: String,
    pub max_message_size: usize,
    pub max_recipients: usize,
    pub max_connections: usize,
    /// Require SMTP AUTH. Defaults to `true` in staging mode and `false` in local mode.
    pub require_auth: Option<bool>,
    /// Offer STARTTLS (and enable `tls_listen`). Uses `tls_cert`/`tls_key` or a self-signed pair.
    pub tls: bool,
    pub tls_cert: Option<PathBuf>,
    pub tls_key: Option<PathBuf>,
    /// Allow AUTH over a non-TLS connection. Defaults to `true` (dev tool), set to `false` on
    /// internet-facing servers.
    pub allow_insecure_auth: bool,
}

/// IMAP access to the inboxes, for applications that read mail. Off unless `listen` is set.
/// TLS, the certificate and `allow_insecure_auth` come from the `[smtp]` section.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ImapConfig {
    /// Listen address (e.g. `0.0.0.0:1143`). IMAP is disabled when unset.
    pub listen: Option<String>,
    /// Optional implicit-TLS listener (IMAPS, usually port 993). Needs `smtp.tls = true`.
    pub tls_listen: Option<String>,
    pub max_connections: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthConfig {
    /// Require login for the UI/API. Defaults to `false` in local mode, `true` in staging mode.
    pub enabled: Option<bool>,
    pub session_ttl_hours: u64,
    /// Mark cookies `Secure`. Defaults to `true` when the public URL is HTTPS.
    pub secure_cookies: Option<bool>,
    /// Create this admin on first start if no user exists (otherwise the UI shows a setup page).
    pub initial_admin_email: Option<String>,
    pub initial_admin_password: Option<String>,
    /// Allow email/password login. Can be turned off when OIDC is the only sign-in method.
    pub password_login: bool,
    /// Failed logins allowed per IP and minute before requests are throttled.
    pub login_rate_limit: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OidcConfig {
    pub enabled: bool,
    pub issuer_url: String,
    pub client_id: String,
    pub client_secret: String,
    /// Label of the login button ("Sign in with …").
    pub display_name: String,
    pub scopes: Vec<String>,
    /// Create users automatically on first OIDC login.
    pub auto_create_users: bool,
    /// Only accept these email domains (empty = any).
    pub allowed_domains: Vec<String>,
    /// Emails promoted to instance admin on login.
    pub admin_emails: Vec<String>,
    /// Claim holding group names, and the group that grants instance admin.
    pub groups_claim: Option<String>,
    pub admin_group: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RetentionConfig {
    /// Default retention for projects without their own setting (hours, 0 = keep forever).
    pub default_hours: u64,
    /// Default cap of stored messages per project (0 = unlimited). Oldest are pruned first.
    pub default_max_messages: u64,
    pub sweep_interval_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WebhookConfig {
    pub timeout_secs: u64,
    pub max_attempts: u32,
    /// Allow webhooks to loopback/private addresses. Useful for CI runners, so on by default;
    /// disable on multi-tenant servers to prevent SSRF.
    pub allow_private_networks: bool,
    /// Largest attachment (bytes) inlined as base64 in webhook payloads.
    pub max_inline_attachment: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    /// UI mode for new users and for local mode: `simple` or `advanced`.
    pub default_mode: String,
    /// Documentation link shown in the UI.
    pub docs_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LogConfig {
    /// `tracing` filter, e.g. `info` or `mailcove=debug,tower_http=info`.
    pub level: String,
    /// `text` or `json`.
    pub format: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::Local,
            database: "mailcove.db".into(),
            http: HttpConfig::default(),
            smtp: SmtpConfig::default(),
            imap: ImapConfig::default(),
            auth: AuthConfig::default(),
            oidc: OidcConfig::default(),
            retention: RetentionConfig::default(),
            webhooks: WebhookConfig::default(),
            ui: UiConfig::default(),
            log: LogConfig::default(),
            demo: false,
        }
    }
}

impl Default for HttpConfig {
    fn default() -> Self {
        Self { listen: "0.0.0.0:8025".into(), public_url: None, trust_proxy: false, allowed_origins: vec![] }
    }
}

impl Default for SmtpConfig {
    fn default() -> Self {
        Self {
            listen: "0.0.0.0:1025".into(),
            tls_listen: None,
            hostname: "mailcove".into(),
            max_message_size: 25 * 1024 * 1024,
            max_recipients: 500,
            max_connections: 512,
            require_auth: None,
            tls: false,
            tls_cert: None,
            tls_key: None,
            allow_insecure_auth: true,
        }
    }
}

impl Default for ImapConfig {
    fn default() -> Self {
        Self { listen: None, tls_listen: None, max_connections: 256 }
    }
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            enabled: None,
            session_ttl_hours: 24 * 7,
            secure_cookies: None,
            initial_admin_email: None,
            initial_admin_password: None,
            password_login: true,
            login_rate_limit: 10,
        }
    }
}

impl Default for RetentionConfig {
    fn default() -> Self {
        Self { default_hours: 0, default_max_messages: 0, sweep_interval_secs: 60 }
    }
}

impl Default for WebhookConfig {
    fn default() -> Self {
        Self { timeout_secs: 10, max_attempts: 5, allow_private_networks: true, max_inline_attachment: 5 * 1024 * 1024 }
    }
}

impl Default for UiConfig {
    fn default() -> Self {
        Self { default_mode: "simple".into(), docs_url: "https://ndnci.github.io/mailcove/".into() }
    }
}

impl Default for LogConfig {
    fn default() -> Self {
        Self { level: "info".into(), format: "text".into() }
    }
}

/// Values given on the command line; they win over the file and the environment.
#[derive(Debug, Default, Clone, clap::Args)]
pub struct CliOverrides {
    /// Path to a TOML configuration file.
    #[arg(long, short = 'c', env = "MAILCOVE_CONFIG", global = true)]
    pub config: Option<PathBuf>,
    /// `local` (no login) or `staging` (login + SMTP auth).
    #[arg(long, value_enum, global = true)]
    pub mode: Option<Mode>,
    /// SQLite database path or `:memory:`.
    #[arg(long, global = true)]
    pub database: Option<String>,
    /// HTTP listen address.
    #[arg(long, global = true)]
    pub http: Option<String>,
    /// SMTP listen address.
    #[arg(long, global = true)]
    pub smtp: Option<String>,
    /// IMAP listen address (IMAP is off without it).
    #[arg(long, global = true)]
    pub imap: Option<String>,
    /// Seed demo data.
    #[arg(long, global = true)]
    pub demo: bool,
}

impl Config {
    pub fn load(cli: &CliOverrides) -> anyhow::Result<Self> {
        let mut figment = Figment::from(Serialized::defaults(Config::default()));
        match &cli.config {
            Some(path) => figment = figment.merge(Toml::file_exact(path)),
            None => figment = figment.merge(Toml::file("mailcove.toml")),
        }
        figment = figment.merge(Env::prefixed("MAILCOVE_").ignore(&["CONFIG"]).split("__").map(|k| k.as_str().to_ascii_lowercase().into()));
        let mut config: Config = figment.extract()?;
        if let Some(mode) = cli.mode {
            config.mode = mode;
        }
        if let Some(db) = &cli.database {
            config.database = db.clone();
        }
        if let Some(http) = &cli.http {
            config.http.listen = http.clone();
        }
        if let Some(smtp) = &cli.smtp {
            config.smtp.listen = smtp.clone();
        }
        if let Some(imap) = &cli.imap {
            config.imap.listen = Some(imap.clone());
        }
        if cli.demo {
            config.demo = true;
        }
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> anyhow::Result<()> {
        if self.oidc.enabled && (self.oidc.issuer_url.is_empty() || self.oidc.client_id.is_empty()) {
            anyhow::bail!("oidc.enabled requires oidc.issuer_url and oidc.client_id");
        }
        if !self.auth_enabled() && self.oidc.enabled {
            anyhow::bail!("oidc requires authentication; use staging mode or set auth.enabled = true");
        }
        if !matches!(self.ui.default_mode.as_str(), "simple" | "advanced") {
            anyhow::bail!("ui.default_mode must be `simple` or `advanced`");
        }
        if self.smtp.tls_cert.is_some() != self.smtp.tls_key.is_some() {
            anyhow::bail!("smtp.tls_cert and smtp.tls_key must be set together");
        }
        Ok(())
    }

    pub fn auth_enabled(&self) -> bool {
        self.auth.enabled.unwrap_or(self.mode == Mode::Staging)
    }

    pub fn smtp_require_auth(&self) -> bool {
        self.smtp.require_auth.unwrap_or(self.mode == Mode::Staging)
    }

    pub fn public_url(&self) -> String {
        match &self.http.public_url {
            Some(url) => url.trim_end_matches('/').to_string(),
            None => {
                let host = self.http.listen.replace("0.0.0.0", "localhost").replace("[::]", "localhost");
                format!("http://{host}")
            }
        }
    }

    pub fn secure_cookies(&self) -> bool {
        self.auth.secure_cookies.unwrap_or_else(|| self.public_url().starts_with("https://"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_drives_auth_defaults() {
        let mut c = Config::default();
        assert!(!c.auth_enabled());
        assert!(!c.smtp_require_auth());
        c.mode = Mode::Staging;
        assert!(c.auth_enabled());
        assert!(c.smtp_require_auth());
        c.auth.enabled = Some(false);
        assert!(!c.auth_enabled());
    }

    #[test]
    fn public_url_defaults_to_listen_address() {
        let c = Config::default();
        assert_eq!(c.public_url(), "http://localhost:8025");
    }
}
