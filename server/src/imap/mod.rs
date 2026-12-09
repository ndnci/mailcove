//! IMAP4rev1 access to the inboxes, for applications that read mail (RFC 3501 subset).
//!
//! An IMAP account is one inbox, opened with its SMTP credentials. `INBOX` is the captured mail;
//! other folders only hold what a client puts there. Nothing is ever sent anywhere.

mod fetch;
mod lex;
mod search;
mod session;
#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

use crate::smtp::Stream;
use crate::state::AppState;
use crate::tls;

/// Binds the IMAP listeners when `imap.listen` is set; returns the address of the main one.
pub async fn start(state: AppState) -> anyhow::Result<Option<SocketAddr>> {
    let Some(listen) = state.config.imap.listen.clone().filter(|l| !l.trim().is_empty()) else { return Ok(None) };
    let tls = if state.config.smtp.tls { Some(TlsAcceptor::from(tls::server_config(&state.config.smtp)?)) } else { None };
    let limit = Arc::new(Semaphore::new(state.config.imap.max_connections.max(1)));

    let listener = TcpListener::bind(&listen).await?;
    let local = listener.local_addr()?;
    tracing::info!(addr = %local, starttls = tls.is_some(), "IMAP server listening");
    tokio::spawn(accept_loop(state.clone(), listener, tls.clone(), false, limit.clone()));

    if let (Some(addr), Some(_)) = (&state.config.imap.tls_listen, &tls) {
        let listener = TcpListener::bind(addr).await?;
        tracing::info!(addr = %listener.local_addr()?, "IMAPS (implicit TLS) listening");
        tokio::spawn(accept_loop(state, listener, tls, true, limit));
    }
    Ok(Some(local))
}

async fn accept_loop(state: AppState, listener: TcpListener, tls: Option<TlsAcceptor>, implicit: bool, limit: Arc<Semaphore>) {
    loop {
        let (socket, peer) = match listener.accept().await {
            Ok(conn) => conn,
            Err(e) => {
                tracing::warn!(error = %e, "IMAP accept failed");
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(permit) = limit.clone().try_acquire_owned() else {
            tracing::warn!(%peer, "IMAP connection limit reached");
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
