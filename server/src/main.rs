//! Mailcove: a lightweight SMTP capture server with a modern web UI, multi-project isolation and
//! a CI-friendly API. One binary runs SMTP, HTTP, SSE, webhooks and housekeeping.

mod api;
mod auth;
mod authz;
mod cli;
mod config;
mod crypto;
mod db;
mod demo;
mod error;
mod events;
mod imap;
mod ingest;
mod mail;
mod retention;
mod smtp;
mod state;
mod store;
mod tls;
mod ui;
mod util;
mod webhooks;

#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::process::ExitCode;

use clap::Parser;
use tracing_subscriber::EnvFilter;

use crate::cli::{Cli, Command};
use crate::config::Config;
use crate::state::AppState;

fn init_tracing(config: &Config) {
    let filter = EnvFilter::try_from_env("MAILCOVE_LOG").unwrap_or_else(|_| EnvFilter::new(&config.log.level));
    let ansi = std::io::IsTerminal::is_terminal(&std::io::stdout());
    let builder = tracing_subscriber::fmt().with_env_filter(filter).with_target(false).with_ansi(ansi);
    if config.log.format == "json" {
        builder.json().init();
    } else {
        builder.compact().init();
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        None | Some(Command::Serve) => serve(&cli.overrides).await.map(|_| ExitCode::SUCCESS),
        Some(command) => cli::run_client(command, &cli.overrides).await,
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

async fn serve(overrides: &config::CliOverrides) -> anyhow::Result<()> {
    let config = Config::load(overrides)?;
    init_tracing(&config);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), mode = ?config.mode, database = %config.database, "starting Mailcove");

    let db = db::connect(&config.database).await?;
    store::projects::ensure_default(&db).await?;
    bootstrap_admin(&config, &db).await?;

    let oidc = if config.oidc.enabled {
        match auth::oidc::Oidc::discover(&config.oidc, &config.public_url()).await {
            Ok(o) => Some(o),
            Err(e) => {
                tracing::error!(error = %e, "OIDC is enabled but discovery failed; single sign-on is unavailable");
                None
            }
        }
    } else {
        None
    };

    let http_addr: SocketAddr =
        config.http.listen.parse().map_err(|e| anyhow::anyhow!("invalid http.listen {}: {e}", config.http.listen))?;
    if !config.auth_enabled() && !http_addr.ip().is_loopback() {
        tracing::warn!("authentication is disabled and the UI is reachable from the network; use `--mode staging` on shared servers");
    }

    let state = AppState::new(config, db, oidc)?;
    smtp::start(state.clone()).await?;
    imap::start(state.clone()).await?;
    webhooks::spawn(state.clone());
    retention::spawn(state.clone());
    if state.config.demo {
        if let Err(e) = demo::seed(&state).await {
            tracing::warn!(error = %e, "cannot seed demo data");
        }
    }

    let listener = tokio::net::TcpListener::bind(http_addr).await?;
    tracing::info!(addr = %listener.local_addr()?, url = %state.public_url, "HTTP server listening");
    axum::serve(listener, api::router(state).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    tracing::info!("bye");
    Ok(())
}

async fn bootstrap_admin(config: &Config, db: &db::Db) -> anyhow::Result<()> {
    let (Some(email), Some(password)) = (&config.auth.initial_admin_email, &config.auth.initial_admin_password) else { return Ok(()) };
    if store::users::count(db).await.map_err(|e| anyhow::anyhow!(e.message))? > 0 {
        return Ok(());
    }
    util::validate_email(email).map_err(|e| anyhow::anyhow!("auth.initial_admin_email: {}", e.message))?;
    util::validate_password(password).map_err(|e| anyhow::anyhow!("auth.initial_admin_password: {}", e.message))?;
    store::users::create(
        db,
        store::users::NewUser { email, name: "", password: Some(password), role: "admin", ui_mode: "advanced", oidc: None },
    )
    .await
    .map_err(|e| anyhow::anyhow!(e.message))?;
    tracing::info!(%email, "initial admin created");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
