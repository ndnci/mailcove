//! One SMTP session (RFC 5321) with ESMTP extensions, STARTTLS, AUTH PLAIN/LOGIN and fault
//! simulation.

use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rand::Rng;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsAcceptor;

use crate::crypto;
use crate::ingest::{self, Envelope};
use crate::mail::parse;
use crate::state::{AppState, Metrics};
use crate::store::inboxes::{self, InboxRow, Simulation};
use crate::util::glob_match;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(300);
const DATA_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_COMMAND: u64 = 4096;
const MAX_AUTH_FAILURES: u8 = 3;

pub enum Stream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::server::TlsStream<TcpStream>>),
}

impl AsyncRead for Stream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_flush(cx),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

pub async fn refuse_busy(mut socket: TcpStream) {
    let _ = socket.write_all(b"421 4.3.2 Too many connections, try again later\r\n").await;
    let _ = socket.shutdown().await;
}

struct Session {
    state: AppState,
    peer: SocketAddr,
    secure: bool,
    helo: Option<String>,
    authenticated: bool,
    auth_username: Option<String>,
    auth_inbox: Option<InboxRow>,
    auth_failures: u8,
    from: Option<String>,
    to: Vec<String>,
    /// Inbox used for RCPT-time simulation (before headers are known).
    envelope_inbox: Option<InboxRow>,
}

enum Flow {
    Continue,
    Quit,
    StartTls,
}

pub async fn run(state: AppState, stream: Stream, peer: SocketAddr, tls: Option<TlsAcceptor>) {
    Metrics::inc(&state.metrics.smtp_connections);
    Metrics::inc(&state.metrics.smtp_active);
    let secure = matches!(stream, Stream::Tls(_));
    let mut session = Session {
        state: state.clone(),
        peer,
        secure,
        helo: None,
        authenticated: false,
        auth_username: None,
        auth_inbox: None,
        auth_failures: 0,
        from: None,
        to: vec![],
        envelope_inbox: None,
    };
    let mut reader = BufReader::new(stream);
    let greeting = format!("220 {} ESMTP Mailcove ready", state.config.smtp.hostname);
    if send(&mut reader, &greeting).await.is_ok() {
        loop {
            let Some(line) = read_line(&mut reader, COMMAND_TIMEOUT).await else { break };
            match session.command(&mut reader, &line, tls.is_some()).await {
                Ok(Flow::Continue) => {}
                Ok(Flow::Quit) | Err(_) => break,
                Ok(Flow::StartTls) => {
                    let Some(acceptor) = &tls else { break };
                    // Anything pipelined after STARTTLS must be discarded (RFC 3207).
                    let Stream::Plain(tcp) = reader.into_inner() else {
                        Metrics::dec(&state.metrics.smtp_active);
                        return;
                    };
                    match acceptor.accept(tcp).await {
                        Ok(s) => {
                            reader = BufReader::new(Stream::Tls(Box::new(s)));
                            session.reset_after_tls();
                        }
                        Err(e) => {
                            tracing::debug!(%peer, error = %e, "STARTTLS handshake failed");
                            Metrics::dec(&state.metrics.smtp_active);
                            return;
                        }
                    }
                }
            }
        }
    }
    let _ = reader.get_mut().shutdown().await;
    Metrics::dec(&state.metrics.smtp_active);
}

async fn send(reader: &mut BufReader<Stream>, line: &str) -> std::io::Result<()> {
    let stream = reader.get_mut();
    stream.write_all(line.as_bytes()).await?;
    stream.write_all(b"\r\n").await?;
    stream.flush().await
}

async fn read_line(reader: &mut BufReader<Stream>, timeout: Duration) -> Option<String> {
    let mut buf = Vec::new();
    let read = tokio::time::timeout(timeout, (&mut *reader).take(MAX_COMMAND).read_until(b'\n', &mut buf)).await;
    match read {
        Ok(Ok(0)) | Err(_) | Ok(Err(_)) => None,
        Ok(Ok(_)) => Some(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string()),
    }
}

/// Address inside `<...>` after `FROM:` / `TO:`, plus the ESMTP parameters.
fn parse_path(arg: &str) -> Option<(String, Vec<String>)> {
    let arg = arg.trim();
    let (path, rest) = if let Some(start) = arg.find('<') {
        let end = arg[start..].find('>')? + start;
        (arg[start + 1..end].to_string(), &arg[end + 1..])
    } else {
        let mut parts = arg.splitn(2, ' ');
        (parts.next().unwrap_or_default().to_string(), parts.next().unwrap_or_default())
    };
    // Strip source routes (`@a,@b:user@c`).
    let path = path.rsplit(':').next().unwrap_or_default().trim().to_string();
    let params = rest.split_whitespace().map(str::to_string).collect();
    Some((path, params))
}

impl Session {
    fn reset_transaction(&mut self) {
        self.from = None;
        self.to.clear();
        self.envelope_inbox = None;
    }

    fn reset_after_tls(&mut self) {
        self.secure = true;
        self.helo = None;
        self.authenticated = false;
        self.auth_username = None;
        self.auth_inbox = None;
        self.reset_transaction();
    }

    fn require_auth(&self) -> bool {
        self.state.config.smtp_require_auth()
    }

    fn auth_allowed(&self) -> bool {
        self.secure || self.state.config.smtp.allow_insecure_auth
    }

    async fn simulate_latency(&self, sim: &Simulation) {
        if !sim.enabled || (sim.latency_ms == 0 && sim.latency_jitter_ms == 0) {
            return;
        }
        let jitter = if sim.latency_jitter_ms > 0 { rand::thread_rng().gen_range(0..=sim.latency_jitter_ms) } else { 0 };
        tokio::time::sleep(Duration::from_millis(sim.latency_ms + jitter)).await;
    }

    async fn command(&mut self, reader: &mut BufReader<Stream>, line: &str, tls_available: bool) -> std::io::Result<Flow> {
        let (verb, arg) = match line.split_once(' ') {
            Some((v, a)) => (v.to_ascii_uppercase(), a.trim().to_string()),
            None => (line.trim().to_ascii_uppercase(), String::new()),
        };
        let state = self.state.clone();
        let cfg = &state.config.smtp;
        match verb.as_str() {
            "EHLO" | "HELO" => {
                if arg.is_empty() {
                    send(reader, "501 5.5.4 Syntax: EHLO hostname").await?;
                    return Ok(Flow::Continue);
                }
                self.helo = Some(arg.chars().take(255).collect());
                self.reset_transaction();
                if verb == "HELO" {
                    send(reader, &format!("250 {}", cfg.hostname)).await?;
                    return Ok(Flow::Continue);
                }
                let mut lines = vec![
                    format!("{} greets {}", cfg.hostname, self.helo.as_deref().unwrap_or_default()),
                    "PIPELINING".into(),
                    format!("SIZE {}", cfg.max_message_size),
                    "8BITMIME".into(),
                    "SMTPUTF8".into(),
                    "ENHANCEDSTATUSCODES".into(),
                ];
                if tls_available && !self.secure {
                    lines.push("STARTTLS".into());
                }
                if self.auth_allowed() {
                    lines.push("AUTH PLAIN LOGIN".into());
                }
                lines.push("HELP".into());
                let last = lines.len() - 1;
                for (i, l) in lines.iter().enumerate() {
                    send(reader, &format!("250{}{l}", if i == last { ' ' } else { '-' })).await?;
                }
            }
            "STARTTLS" => {
                if !tls_available || self.secure {
                    send(reader, "502 5.5.1 STARTTLS not available").await?;
                } else {
                    send(reader, "220 2.0.0 Ready to start TLS").await?;
                    return Ok(Flow::StartTls);
                }
            }
            "AUTH" => return self.auth(reader, &arg).await,
            "MAIL" => {
                if self.helo.is_none() {
                    send(reader, "503 5.5.1 Send EHLO first").await?;
                } else if self.require_auth() && !self.authenticated {
                    send(reader, "530 5.7.0 Authentication required").await?;
                } else if self.from.is_some() {
                    send(reader, "503 5.5.1 Nested MAIL command").await?;
                } else if !arg.to_ascii_uppercase().starts_with("FROM:") {
                    send(reader, "501 5.5.4 Syntax: MAIL FROM:<address>").await?;
                } else if let Some((path, params)) = parse_path(&arg[5..]) {
                    let declared =
                        params.iter().find_map(|p| p.to_ascii_uppercase().strip_prefix("SIZE=").and_then(|s| s.parse::<usize>().ok()));
                    if declared.map(|s| s > cfg.max_message_size).unwrap_or(false) {
                        send(reader, "552 5.3.4 Message size exceeds fixed limit").await?;
                    } else {
                        self.from = Some(path);
                        send(reader, "250 2.1.0 Ok").await?;
                    }
                } else {
                    send(reader, "501 5.1.7 Bad sender address syntax").await?;
                }
            }
            "RCPT" => self.rcpt(reader, &arg).await?,
            "DATA" => {
                if self.from.is_none() || self.to.is_empty() {
                    send(reader, "503 5.5.1 Need MAIL and RCPT first").await?;
                } else {
                    send(reader, "354 End data with <CR><LF>.<CR><LF>").await?;
                    return self.data(reader).await;
                }
            }
            "RSET" => {
                self.reset_transaction();
                send(reader, "250 2.0.0 Ok").await?;
            }
            "NOOP" => send(reader, "250 2.0.0 Ok").await?,
            "VRFY" => send(reader, "252 2.5.2 Cannot VRFY user, but will accept message").await?,
            "HELP" => send(reader, "214 2.0.0 Mailcove captures every message; see the documentation").await?,
            "QUIT" => {
                send(reader, "221 2.0.0 Bye").await?;
                return Ok(Flow::Quit);
            }
            "" => send(reader, "500 5.5.2 Empty command").await?,
            _ => send(reader, "502 5.5.2 Command not implemented").await?,
        }
        Ok(Flow::Continue)
    }

    async fn auth(&mut self, reader: &mut BufReader<Stream>, arg: &str) -> std::io::Result<Flow> {
        if self.helo.is_none() {
            send(reader, "503 5.5.1 Send EHLO first").await?;
            return Ok(Flow::Continue);
        }
        if self.authenticated {
            send(reader, "503 5.5.1 Already authenticated").await?;
            return Ok(Flow::Continue);
        }
        if !self.auth_allowed() {
            send(reader, "538 5.7.11 Encryption required for requested authentication mechanism").await?;
            return Ok(Flow::Continue);
        }
        let mut parts = arg.split_whitespace();
        let mechanism = parts.next().unwrap_or_default().to_ascii_uppercase();
        let initial = parts.next().map(str::to_string);
        let decode = |s: &str| STANDARD.decode(s.trim()).ok().map(|b| String::from_utf8_lossy(&b).to_string());
        let credentials = match mechanism.as_str() {
            "PLAIN" => {
                let response = match initial {
                    Some(r) => r,
                    None => {
                        send(reader, "334 ").await?;
                        let Some(r) = read_line(reader, COMMAND_TIMEOUT).await else { return Ok(Flow::Quit) };
                        r
                    }
                };
                if response == "*" {
                    send(reader, "501 5.0.0 Authentication cancelled").await?;
                    return Ok(Flow::Continue);
                }
                decode(&response).and_then(|s| {
                    let mut f = s.split('\0');
                    let _authzid = f.next()?;
                    Some((f.next()?.to_string(), f.next()?.to_string()))
                })
            }
            "LOGIN" => {
                let user = match initial {
                    Some(u) => u,
                    None => {
                        send(reader, "334 VXNlcm5hbWU6").await?;
                        let Some(u) = read_line(reader, COMMAND_TIMEOUT).await else { return Ok(Flow::Quit) };
                        u
                    }
                };
                send(reader, "334 UGFzc3dvcmQ6").await?;
                let Some(pass) = read_line(reader, COMMAND_TIMEOUT).await else { return Ok(Flow::Quit) };
                if user == "*" || pass == "*" {
                    send(reader, "501 5.0.0 Authentication cancelled").await?;
                    return Ok(Flow::Continue);
                }
                decode(&user).zip(decode(&pass))
            }
            _ => {
                send(reader, "504 5.5.4 Unrecognized authentication mechanism").await?;
                return Ok(Flow::Continue);
            }
        };
        let Some((username, password)) = credentials else {
            send(reader, "501 5.5.2 Cannot decode response").await?;
            return Ok(Flow::Continue);
        };
        match self.check_credentials(&username, &password).await {
            Some(inbox) => {
                self.authenticated = true;
                self.auth_username = Some(username);
                self.auth_inbox = inbox;
                send(reader, "235 2.7.0 Authentication successful").await?;
            }
            None => {
                self.auth_failures += 1;
                tracing::info!(peer = %self.peer, "SMTP authentication failed");
                tokio::time::sleep(Duration::from_millis(500)).await;
                send(reader, "535 5.7.8 Authentication credentials invalid").await?;
                if self.auth_failures >= MAX_AUTH_FAILURES {
                    send(reader, "421 4.7.0 Too many authentication failures").await?;
                    return Ok(Flow::Quit);
                }
            }
        }
        Ok(Flow::Continue)
    }

    /// `Some(Some(inbox))` for valid project credentials, `Some(None)` when unknown credentials
    /// are tolerated (authentication not required), `None` when rejected.
    async fn check_credentials(&self, username: &str, password: &str) -> Option<Option<InboxRow>> {
        let found = inboxes::by_smtp_username(&self.state.db, username).await.ok().flatten();
        match found {
            Some(inbox) => {
                let hash = inbox.smtp_password_hash.clone()?;
                let password = password.to_string();
                let ok = tokio::task::spawn_blocking(move || crypto::verify_password(&password, &hash)).await.unwrap_or(false);
                ok.then_some(Some(inbox))
            }
            None if !self.require_auth() => Some(None),
            None => {
                let password = password.to_string();
                let _ = tokio::task::spawn_blocking(move || crypto::dummy_verify(&password)).await;
                None
            }
        }
    }

    fn envelope(&self) -> Envelope {
        Envelope {
            from: self.from.clone().unwrap_or_default(),
            to: self.to.clone(),
            remote_addr: self.peer.ip().to_string(),
            auth_inbox: self.auth_inbox.clone(),
            smtp_username: self.auth_username.clone(),
        }
    }

    async fn rcpt(&mut self, reader: &mut BufReader<Stream>, arg: &str) -> std::io::Result<()> {
        if self.from.is_none() {
            return send(reader, "503 5.5.1 Need MAIL before RCPT").await;
        }
        if !arg.to_ascii_uppercase().starts_with("TO:") {
            return send(reader, "501 5.5.4 Syntax: RCPT TO:<address>").await;
        }
        let Some((path, _)) = parse_path(&arg[3..]).filter(|(p, _)| !p.is_empty()) else {
            return send(reader, "501 5.1.3 Bad recipient address syntax").await;
        };
        if self.to.len() >= self.state.config.smtp.max_recipients {
            return send(reader, "452 4.5.3 Too many recipients").await;
        }
        self.to.push(path.clone());
        let inbox = ingest::route(&self.state, &self.envelope(), &parse::Indexed::default()).await.ok();
        let sim = inbox.as_ref().map(InboxRow::simulation).unwrap_or_default();
        self.envelope_inbox = inbox;
        self.simulate_latency(&sim).await;
        if sim.enabled {
            if sim.reject_recipients.iter().any(|p| glob_match(p, &path)) {
                self.to.pop();
                Metrics::inc(&self.state.metrics.messages_rejected);
                return send(reader, "550 5.1.1 Recipient rejected (simulated)").await;
            }
            if sim.tempfail_recipients.iter().any(|p| glob_match(p, &path)) {
                self.to.pop();
                Metrics::inc(&self.state.metrics.messages_rejected);
                return send(reader, "450 4.2.1 Mailbox temporarily unavailable (simulated)").await;
            }
        }
        send(reader, "250 2.1.5 Ok").await
    }

    async fn data(&mut self, reader: &mut BufReader<Stream>) -> std::io::Result<Flow> {
        let max = self.state.config.smtp.max_message_size;
        let mut body = Vec::with_capacity(16 * 1024);
        let mut too_big = false;
        loop {
            let mut line = Vec::new();
            let read = tokio::time::timeout(DATA_TIMEOUT, (&mut *reader).take(1 << 20).read_until(b'\n', &mut line)).await;
            match read {
                Ok(Ok(0)) | Err(_) | Ok(Err(_)) => return Ok(Flow::Quit),
                Ok(Ok(_)) => {}
            }
            if line == b".\r\n" || line == b".\n" {
                break;
            }
            let content = if line.starts_with(b"..") { &line[1..] } else { &line[..] };
            if body.len() + content.len() > max {
                too_big = true;
                continue;
            }
            body.extend_from_slice(content);
        }
        let flow = self.finish_data(reader, body, too_big).await;
        self.reset_transaction();
        flow
    }

    async fn finish_data(&mut self, reader: &mut BufReader<Stream>, body: Vec<u8>, too_big: bool) -> std::io::Result<Flow> {
        if too_big {
            Metrics::inc(&self.state.metrics.messages_rejected);
            send(reader, "552 5.3.4 Message size exceeds fixed limit").await?;
            return Ok(Flow::Continue);
        }
        let envelope = self.envelope();
        let received = format!(
            "Received: from {} ({}) by {} (Mailcove) with {}; {}\r\n",
            self.helo.as_deref().unwrap_or("unknown"),
            self.peer.ip(),
            self.state.config.smtp.hostname,
            match (self.secure, self.authenticated) {
                (true, true) => "ESMTPSA",
                (true, false) => "ESMTPS",
                (false, true) => "ESMTPA",
                (false, false) => "ESMTP",
            },
            chrono::Utc::now().to_rfc2822()
        );
        let mut raw = received.into_bytes();
        raw.extend_from_slice(&body);
        let idx = parse::index(&raw);
        let inbox = match ingest::route(&self.state, &envelope, &idx).await {
            Ok(i) => i,
            Err(e) => {
                tracing::warn!(error = %e.message, "cannot route message");
                send(reader, "451 4.3.0 Temporary server error").await?;
                return Ok(Flow::Continue);
            }
        };
        let sim = inbox.simulation();
        if sim.enabled {
            self.simulate_latency(&sim).await;
            if sim.max_size > 0 && raw.len() as u64 > sim.max_size {
                Metrics::inc(&self.state.metrics.messages_rejected);
                send(reader, "552 5.3.4 Message size exceeds inbox limit (simulated)").await?;
                return Ok(Flow::Continue);
            }
            if sim.quota_per_hour > 0 && inboxes::recent_count(&self.state.db, &inbox.id).await.unwrap_or(0) >= sim.quota_per_hour as i64 {
                Metrics::inc(&self.state.metrics.messages_rejected);
                send(reader, "452 4.2.2 Mailbox quota exceeded (simulated)").await?;
                return Ok(Flow::Continue);
            }
            let roll = rand::thread_rng().gen_range(0..100u8);
            if sim.disconnect_rate > 0 && roll < sim.disconnect_rate {
                Metrics::inc(&self.state.metrics.messages_rejected);
                tracing::debug!(peer = %self.peer, "simulated disconnect");
                return Ok(Flow::Quit);
            }
            let roll = rand::thread_rng().gen_range(0..100u8);
            if sim.reject_rate > 0 && roll < sim.reject_rate {
                Metrics::inc(&self.state.metrics.messages_rejected);
                let code = if sim.reject_code == 0 { 451 } else { sim.reject_code };
                let text = if sim.reject_message.is_empty() {
                    "Message rejected (simulated)".to_string()
                } else {
                    sim.reject_message.replace(['\r', '\n'], " ")
                };
                let class = if code >= 500 { "5.7.1" } else { "4.7.1" };
                send(reader, &format!("{code} {class} {text}")).await?;
                return Ok(Flow::Continue);
            }
        }
        match ingest::store(&self.state, &inbox, &envelope, &raw, &idx).await {
            Ok(summary) => send(reader, &format!("250 2.0.0 Ok: queued as {}", summary.id)).await?,
            Err(e) => {
                tracing::warn!(error = %e.message, "cannot store message");
                send(reader, "451 4.3.0 Temporary server error").await?;
            }
        }
        Ok(Flow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::parse_path;

    #[test]
    fn paths() {
        assert_eq!(parse_path("<a@b.c> SIZE=10").unwrap(), ("a@b.c".to_string(), vec!["SIZE=10".to_string()]));
        assert_eq!(parse_path("<>").unwrap().0, "");
        assert_eq!(parse_path("<@relay:a@b.c>").unwrap().0, "a@b.c");
        assert_eq!(parse_path("a@b.c").unwrap().0, "a@b.c");
    }
}
