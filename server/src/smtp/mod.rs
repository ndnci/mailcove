//! Receive-only SMTP server. Mailcove never relays: every accepted message is stored and
//! nothing is ever sent onwards.

pub mod client;
mod session;

use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

use crate::state::AppState;
use crate::tls;

pub use session::Stream;

/// Binds the listeners and returns the address of the main SMTP listener.
pub async fn start(state: AppState) -> anyhow::Result<std::net::SocketAddr> {
    let tls = if state.config.smtp.tls { Some(TlsAcceptor::from(tls::server_config(&state.config.smtp)?)) } else { None };
    let limit = Arc::new(Semaphore::new(state.config.smtp.max_connections.max(1)));

    let listener = TcpListener::bind(&state.config.smtp.listen).await?;
    let local = listener.local_addr()?;
    tracing::info!(addr = %local, starttls = tls.is_some(), "SMTP server listening");
    tokio::spawn(accept_loop(state.clone(), listener, tls.clone(), false, limit.clone()));

    if let (Some(addr), Some(_)) = (&state.config.smtp.tls_listen, &tls) {
        let listener = TcpListener::bind(addr).await?;
        tracing::info!(addr = %listener.local_addr()?, "SMTPS (implicit TLS) listening");
        tokio::spawn(accept_loop(state, listener, tls, true, limit));
    }
    Ok(local)
}

async fn accept_loop(state: AppState, listener: TcpListener, tls: Option<TlsAcceptor>, implicit: bool, limit: Arc<Semaphore>) {
    loop {
        let (socket, peer) = match listener.accept().await {
            Ok(conn) => conn,
            Err(e) => {
                tracing::warn!(error = %e, "SMTP accept failed");
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(permit) = limit.clone().try_acquire_owned() else {
            tracing::warn!(%peer, "SMTP connection limit reached");
            tokio::spawn(session::refuse_busy(socket));
            continue;
        };
        let state = state.clone();
        let tls = tls.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let _ = socket.set_nodelay(true);
            let stream = if implicit {
                let Some(acceptor) = &tls else { return };
                match acceptor.accept(socket).await {
                    Ok(s) => Stream::Tls(Box::new(s)),
                    Err(e) => {
                        tracing::debug!(%peer, error = %e, "TLS handshake failed");
                        return;
                    }
                }
            } else {
                Stream::Plain(socket)
            };
            session::run(state, stream, peer, tls).await;
        });
    }
}
