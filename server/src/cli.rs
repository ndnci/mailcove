//! Command-line interface. `mailcove` alone starts the server.

use std::path::PathBuf;
use std::process::ExitCode;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use clap::{Args, Parser, Subcommand};

use crate::config::{CliOverrides, Config};

#[derive(Parser)]
#[command(name = "mailcove", version, about = "SMTP capture server with a modern web UI, built for local development, staging and CI.")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
    #[command(flatten)]
    pub overrides: CliOverrides,
}

#[derive(Subcommand)]
pub enum Command {
    /// Start the SMTP and HTTP servers (default).
    Serve,
    /// Exit 0 when the HTTP server answers /healthz (used by Docker HEALTHCHECK).
    Healthcheck {
        #[arg(long, default_value = "http://127.0.0.1:8025")]
        url: String,
    },
    /// Wait for messages matching filters and print them as JSON (exit 1 on timeout).
    Wait(WaitArgs),
    /// Print the latest message matching filters as JSON.
    Latest(WaitArgs),
    /// Send a test message over SMTP.
    Send(SendArgs),
    /// Administration commands that work directly on the database.
    #[command(subcommand)]
    Admin(AdminCommand),
    /// Print the effective configuration (secrets redacted).
    Config,
}

#[derive(Args)]
pub struct ApiArgs {
    /// Mailcove base URL.
    #[arg(long, env = "MAILCOVE_URL", default_value = "http://127.0.0.1:8025")]
    pub url: String,
    /// API token (not needed when authentication is disabled).
    #[arg(long, env = "MAILCOVE_TOKEN")]
    pub token: Option<String>,
    /// Project id or slug.
    #[arg(long, short, env = "MAILCOVE_PROJECT", default_value = "default")]
    pub project: String,
}

#[derive(Args)]
pub struct WaitArgs {
    #[command(flatten)]
    pub api: ApiArgs,
    #[arg(long)]
    pub to: Option<String>,
    #[arg(long)]
    pub from: Option<String>,
    #[arg(long)]
    pub subject: Option<String>,
    /// Text the body must contain.
    #[arg(long)]
    pub contains: Option<String>,
    /// Full search query.
    #[arg(long, short)]
    pub query: Option<String>,
    #[arg(long)]
    pub inbox: Option<String>,
    /// Ignore messages received before this time (RFC 3339 or a duration like 5m).
    #[arg(long)]
    pub since: Option<String>,
    #[arg(long, default_value_t = 1)]
    pub count: u32,
    #[arg(long, default_value = "30s")]
    pub timeout: String,
    /// Print only one field of the first message: subject, text, html, link, links, code, codes, id.
    #[arg(long)]
    pub field: Option<String>,
}

#[derive(Args)]
pub struct SendArgs {
    #[arg(long, default_value = "127.0.0.1:1025")]
    pub smtp: String,
    #[arg(long, default_value = "sender@example.com")]
    pub from: String,
    #[arg(long, required = true)]
    pub to: Vec<String>,
    #[arg(long, default_value = "Hello from Mailcove")]
    pub subject: String,
    #[arg(long, default_value = "This is a test message sent with `mailcove send`.")]
    pub body: String,
    /// Optional HTML body.
    #[arg(long)]
    pub html: Option<String>,
    /// Files to attach.
    #[arg(long)]
    pub attach: Vec<PathBuf>,
    #[arg(long)]
    pub user: Option<String>,
    #[arg(long, env = "MAILCOVE_SMTP_PASSWORD")]
    pub password: Option<String>,
    /// Extra header `Name: value` (repeatable), e.g. `X-Mailcove-Inbox: ci-42`.
    #[arg(long)]
    pub header: Vec<String>,
}

#[derive(Subcommand)]
pub enum AdminCommand {
    /// Create a user (instance role `admin` or `member`).
    CreateUser {
        #[arg(long)]
        email: String,
        #[arg(long, env = "MAILCOVE_NEW_PASSWORD")]
        password: String,
        #[arg(long, default_value = "member")]
        role: String,
    },
    /// Set a new password for a user and sign them out everywhere.
    ResetPassword {
        #[arg(long)]
        email: String,
        #[arg(long, env = "MAILCOVE_NEW_PASSWORD")]
        password: String,
    },
    /// Create a project token and print its secret (handy to provision CI).
    CreateToken {
        #[arg(long, default_value = "default")]
        project: String,
        #[arg(long, default_value = "ci")]
        name: String,
        /// viewer, member or admin.
        #[arg(long, default_value = "member")]
        role: String,
    },
}

pub async fn run_client(command: Command, overrides: &CliOverrides) -> anyhow::Result<ExitCode> {
    match command {
        Command::Healthcheck { url } => {
            let ok = reqwest::Client::new()
                .get(format!("{}/healthz", url.trim_end_matches('/')))
                .send()
                .await
                .map(|r| r.status().is_success())
                .unwrap_or(false);
            Ok(if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }
        Command::Wait(args) => wait(args, false).await,
        Command::Latest(args) => wait(args, true).await,
        Command::Send(args) => send(args).await,
        Command::Admin(cmd) => admin(cmd, overrides).await,
        Command::Config => {
            let mut config = Config::load(overrides)?;
            if !config.oidc.client_secret.is_empty() {
                config.oidc.client_secret = "***".into();
            }
            if config.auth.initial_admin_password.is_some() {
                config.auth.initial_admin_password = Some("***".into());
            }
            println!("{}", serde_json::to_string_pretty(&config)?);
            Ok(ExitCode::SUCCESS)
        }
        Command::Serve => unreachable!("handled by main"),
    }
}

async fn wait(args: WaitArgs, latest: bool) -> anyhow::Result<ExitCode> {
    let base = args.api.url.trim_end_matches('/');
    let endpoint = if latest { "latest" } else { "wait" };
    let mut params: Vec<(&str, String)> = vec![];
    let mut push = |k: &'static str, v: &Option<String>| {
        if let Some(v) = v {
            params.push((k, v.clone()));
        }
    };
    push("to", &args.to);
    push("from", &args.from);
    push("subject", &args.subject);
    push("contains", &args.contains);
    push("q", &args.query);
    push("inbox", &args.inbox);
    push("since", &args.since);
    if latest {
        params.push(("wait", args.timeout.clone()));
    } else {
        params.push(("timeout", args.timeout.clone()));
        params.push(("count", args.count.to_string()));
    }
    let url = format!("{base}/api/v1/projects/{}/messages/{endpoint}", args.api.project);
    let mut req = reqwest::Client::new().get(url).query(&params);
    if let Some(token) = &args.api.token {
        req = req.bearer_auth(token);
    }
    let res = req.send().await?;
    let status = res.status();
    let body: serde_json::Value = res.json().await.unwrap_or_default();
    if !status.is_success() {
        eprintln!("{}", serde_json::to_string_pretty(&body)?);
        return Ok(ExitCode::FAILURE);
    }
    let first = if latest { body.clone() } else { body["messages"][0].clone() };
    match args.field.as_deref() {
        None => println!("{}", serde_json::to_string_pretty(&body)?),
        Some(field) => {
            let value = match field {
                "link" => first["links"][0].clone(),
                "code" => first["codes"][0].clone(),
                other => first[other].clone(),
            };
            match value {
                serde_json::Value::String(s) => println!("{s}"),
                serde_json::Value::Null => {
                    eprintln!("field `{field}` is empty");
                    return Ok(ExitCode::FAILURE);
                }
                v => println!("{}", serde_json::to_string_pretty(&v)?),
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

async fn send(args: SendArgs) -> anyhow::Result<ExitCode> {
    let boundary = format!("mailcove-{}", crate::crypto::random_alnum(16));
    let date = chrono::Utc::now().to_rfc2822();
    let mut msg = format!(
        "From: {}\r\nTo: {}\r\nSubject: {}\r\nDate: {date}\r\nMessage-ID: <{}@mailcove.local>\r\nMIME-Version: 1.0\r\n",
        args.from,
        args.to.join(", "),
        args.subject,
        uuid::Uuid::new_v4()
    );
    for h in &args.header {
        let clean = h.replace(['\r', '\n'], " ");
        msg.push_str(&clean);
        msg.push_str("\r\n");
    }
    msg.push_str(&format!("Content-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n"));
    msg.push_str(&format!("--{boundary}\r\n"));
    match &args.html {
        Some(html) => {
            let alt = format!("{boundary}-alt");
            msg.push_str(&format!("Content-Type: multipart/alternative; boundary=\"{alt}\"\r\n\r\n"));
            msg.push_str(&format!("--{alt}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{}\r\n", args.body));
            msg.push_str(&format!("--{alt}\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n--{alt}--\r\n"));
        }
        None => msg.push_str(&format!("Content-Type: text/plain; charset=utf-8\r\n\r\n{}\r\n", args.body)),
    }
    for path in &args.attach {
        let bytes = tokio::fs::read(path).await?;
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "attachment".into());
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let encoded = STANDARD.encode(bytes);
        let wrapped = encoded.as_bytes().chunks(76).map(|c| String::from_utf8_lossy(c).to_string()).collect::<Vec<_>>().join("\r\n");
        msg.push_str(&format!(
            "--{boundary}\r\nContent-Type: {mime}; name=\"{name}\"\r\nContent-Disposition: attachment; filename=\"{name}\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{wrapped}\r\n"
        ));
    }
    msg.push_str(&format!("--{boundary}--\r\n"));
    let credentials = match (&args.user, &args.password) {
        (Some(u), Some(p)) => Some((u.as_str(), p.as_str())),
        _ => None,
    };
    let reply = crate::smtp::client::send(
        &args.smtp,
        crate::smtp::client::Outgoing { from: &args.from, to: &args.to, data: msg.as_bytes(), credentials },
    )
    .await?;
    println!("{reply}");
    Ok(ExitCode::SUCCESS)
}

async fn admin(cmd: AdminCommand, overrides: &CliOverrides) -> anyhow::Result<ExitCode> {
    let config = Config::load(overrides)?;
    let db = crate::db::connect(&config.database).await?;
    crate::store::projects::ensure_default(&db).await?;
    let err = |e: crate::error::ApiError| anyhow::anyhow!(e.message);
    match cmd {
        AdminCommand::CreateUser { email, password, role } => {
            crate::util::validate_email(&email).map_err(err)?;
            crate::util::validate_password(&password).map_err(err)?;
            if !matches!(role.as_str(), "admin" | "member") {
                anyhow::bail!("role must be admin or member");
            }
            let user = crate::store::users::create(
                &db,
                crate::store::users::NewUser {
                    email: &email,
                    name: "",
                    password: Some(&password),
                    role: &role,
                    ui_mode: &config.ui.default_mode,
                    oidc: None,
                },
            )
            .await
            .map_err(err)?;
            println!("created user {} ({})", user.email, user.id);
        }
        AdminCommand::ResetPassword { email, password } => {
            crate::util::validate_password(&password).map_err(err)?;
            let user = crate::store::users::by_email(&db, &email)
                .await
                .map_err(err)?
                .ok_or_else(|| anyhow::anyhow!("no user with email {email}"))?;
            crate::store::users::set_password(&db, &user.id, &password).await.map_err(err)?;
            crate::auth::destroy_user_sessions(&db, &user.id).await.map_err(err)?;
            println!("password updated for {}", user.email);
        }
        AdminCommand::CreateToken { project, name, role } => {
            let role = crate::authz::ProjectRole::parse(&role).ok_or_else(|| anyhow::anyhow!("role must be viewer, member or admin"))?;
            let project = crate::store::projects::get(&db, &project).await.map_err(err)?;
            let (_, secret) = crate::store::tokens::create(
                &db,
                crate::store::tokens::NewToken {
                    name: &name,
                    user_id: None,
                    project_id: Some(&project.id),
                    role,
                    created_by: "cli",
                    expires_at: None,
                },
            )
            .await
            .map_err(err)?;
            println!("{secret}");
        }
    }
    Ok(ExitCode::SUCCESS)
}
