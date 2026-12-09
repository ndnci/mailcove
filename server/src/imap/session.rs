//! One IMAP session: authentication, folders, and the commands working on a selected folder.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::broadcast::{self, error::TryRecvError};
use tokio_rustls::TlsAcceptor;

use super::fetch::{self, Item};
use super::lex::{self, Piece, SeqSet, Token};
use super::search::{self, Content, Target};
use crate::crypto;
use crate::error::ApiError;
use crate::events::{Event, EventKind};
use crate::ingest::{self, Envelope};
use crate::mail::parse;
use crate::smtp::Stream;
use crate::state::{AppState, Metrics};
use crate::store::folders::{self, Meta};
use crate::store::inboxes::{self, InboxRow};
use crate::store::messages::{self, Flags, Placement, INBOX};
use crate::store::projects;

/// RFC 3501 asks for at least 30 minutes before an idle client is logged out.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const MAX_LINE: u64 = 64 * 1024;
const MAX_AUTH_FAILURES: u8 = 3;
const FLUSH_THRESHOLD: usize = 256 * 1024;
const MAX_KEYWORDS: usize = 20;
const CAPABILITIES: &str = "IMAP4rev1 LITERAL+ SASL-IR ID IDLE NAMESPACE UIDPLUS MOVE SPECIAL-USE UNSELECT";

pub async fn refuse_busy(mut socket: TcpStream) {
    let _ = socket.write_all(b"* BYE Too many connections, try again later\r\n").await;
    let _ = socket.shutdown().await;
}

/// Why a command did not complete.
enum Fail {
    /// The command was understood but refused.
    No(String),
    /// The command is malformed or not allowed in this state.
    Bad(String),
    /// The connection is gone or must be closed.
    Closed,
}

type Res = Result<String, Fail>;

fn no(text: &str) -> Fail {
    Fail::No(text.to_string())
}

fn bad(text: &str) -> Fail {
    Fail::Bad(text.to_string())
}

impl From<ApiError> for Fail {
    fn from(err: ApiError) -> Self {
        Fail::No(err.message.replace(['\r', '\n'], " "))
    }
}

impl From<std::io::Error> for Fail {
    fn from(_: std::io::Error) -> Self {
        Fail::Closed
    }
}

struct Selected {
    folder: String,
    read_only: bool,
    /// UIDs known to the client, ascending: position + 1 is the message sequence number.
    uids: Vec<i64>,
    /// Something changed in the inbox since `uids` was read.
    dirty: bool,
}

struct Session {
    state: AppState,
    io: BufReader<Stream>,
    peer: SocketAddr,
    secure: bool,
    tls: Option<TlsAcceptor>,
    inbox: Option<InboxRow>,
    selected: Option<Selected>,
    events: broadcast::Receiver<Event>,
    auth_failures: u8,
    out: Vec<u8>,
}

pub async fn run(state: AppState, stream: Stream, peer: SocketAddr, tls: Option<TlsAcceptor>) {
    Metrics::inc(&state.metrics.imap_connections);
    Metrics::inc(&state.metrics.imap_active);
    let mut session = Session {
        secure: matches!(stream, Stream::Tls(_)),
        events: state.events.subscribe(),
        state: state.clone(),
        io: BufReader::new(stream),
        peer,
        tls,
        inbox: None,
        selected: None,
        auth_failures: 0,
        out: Vec::new(),
    };
    let greeting = format!("* OK [CAPABILITY {}] Mailcove IMAP ready", session.capabilities());
    session.line(&greeting);
    if session.flush().await.is_ok() {
        if let Some(mut session) = session.serve().await {
            let _ = session.io.get_mut().shutdown().await;
        }
    }
    Metrics::dec(&state.metrics.imap_active);
}

async fn read_line(io: &mut BufReader<Stream>, timeout: Duration) -> Option<String> {
    let mut buf = Vec::new();
    let read = tokio::time::timeout(timeout, io.take(MAX_LINE).read_until(b'\n', &mut buf)).await;
    match read {
        Ok(Ok(n)) if n > 0 && buf.ends_with(b"\n") => Some(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string()),
        _ => None,
    }
}

fn flag_names(tokens: &[Token]) -> (Vec<String>, Vec<String>) {
    let mut system = Vec::new();
    let mut keywords = Vec::new();
    for name in tokens.iter().filter_map(Token::text) {
        if name.starts_with('\\') {
            system.push(name.to_ascii_lowercase());
        } else if lex::is_keyword(&name) && name.len() <= 50 {
            keywords.push(name);
        }
    }
    (system, keywords)
}

fn apply_system(flags: &mut Flags, names: &[String], value: bool) {
    for name in names {
        match name.as_str() {
            "\\seen" => flags.seen = value,
            "\\flagged" => flags.flagged = value,
            "\\answered" => flags.answered = value,
            "\\draft" => flags.draft = value,
            "\\deleted" => flags.deleted = value,
            _ => {}
        }
    }
}

impl Session {
    fn line(&mut self, text: &str) {
        self.out.extend_from_slice(text.as_bytes());
        self.out.extend_from_slice(b"\r\n");
    }

    async fn flush(&mut self) -> std::io::Result<()> {
        if self.out.is_empty() {
            return Ok(());
        }
        let stream = self.io.get_mut();
        stream.write_all(&self.out).await?;
        self.out.clear();
        stream.flush().await
    }

    fn auth_allowed(&self) -> bool {
        self.secure || self.state.config.smtp.allow_insecure_auth
    }

    fn capabilities(&self) -> String {
        let mut caps = CAPABILITIES.to_string();
        if self.inbox.is_none() {
            if self.tls.is_some() && !self.secure {
                caps.push_str(" STARTTLS");
            }
            caps.push_str(if self.auth_allowed() { " AUTH=PLAIN" } else { " LOGINDISABLED" });
        }
        caps
    }

    /// Runs the session; gives itself back unless the connection is already unusable.
    async fn serve(mut self) -> Option<Self> {
        loop {
            let pieces = match self.read_command().await {
                Ok(Some(pieces)) => pieces,
                _ => return Some(self),
            };
            if pieces.is_empty() {
                continue;
            }
            let tokens = lex::tokenize(&pieces).unwrap_or_default();
            let (Some(tag), Some(name)) = (tokens.first().and_then(Token::atom), tokens.get(1).and_then(Token::atom)) else {
                let tag = tokens.first().and_then(Token::atom).unwrap_or("*").to_string();
                self.line(&format!("{tag} BAD Invalid command"));
                if self.flush().await.is_err() {
                    return Some(self);
                }
                continue;
            };
            let (tag, name) = (tag.to_string(), name.to_ascii_uppercase());
            self.note_events();
            let result = self.dispatch(&name, &tokens[2..]).await;
            let start_tls = name == "STARTTLS" && result.is_ok();
            // A folder may only shrink between commands, never while answering these three.
            if !matches!(name.as_str(), "FETCH" | "STORE" | "SEARCH") && self.sync_mailbox().await.is_err() {
                return Some(self);
            }
            match result {
                Ok(text) => self.line(&format!("{tag} OK {text}")),
                Err(Fail::No(text)) => self.line(&format!("{tag} NO {text}")),
                Err(Fail::Bad(text)) => self.line(&format!("{tag} BAD {text}")),
                Err(Fail::Closed) => {
                    let _ = self.flush().await;
                    return Some(self);
                }
            }
            if self.flush().await.is_err() {
                return Some(self);
            }
            if name == "LOGOUT" {
                return Some(self);
            }
            if start_tls {
                self = self.upgrade().await?;
            }
        }
    }

    /// Switches the connection to TLS after a successful STARTTLS.
    async fn upgrade(self) -> Option<Self> {
        let acceptor = self.tls.clone()?;
        let Session { state, io, peer, tls, events, .. } = self;
        // Anything sent before the handshake is discarded.
        let Stream::Plain(tcp) = io.into_inner() else { return None };
        match acceptor.accept(tcp).await {
            Ok(stream) => Some(Session {
                state,
                io: BufReader::new(Stream::Tls(Box::new(stream))),
                peer,
                secure: true,
                tls,
                inbox: None,
                selected: None,
                events,
                auth_failures: 0,
                out: Vec::new(),
            }),
            Err(e) => {
                tracing::debug!(%peer, error = %e, "IMAP STARTTLS handshake failed");
                None
            }
        }
    }

    /// Reads one command with its literals. `Some(vec![])` means the command was refused here.
    async fn read_command(&mut self) -> Result<Option<Vec<Piece>>, Fail> {
        let max_literal = self.state.config.smtp.max_message_size;
        let mut pieces = Vec::new();
        loop {
            let Some(line) = read_line(&mut self.io, IDLE_TIMEOUT).await else { return Ok(None) };
            let Some((before, size, non_sync)) = lex::literal_marker(&line) else {
                pieces.push(Piece::Text(line));
                return Ok(Some(pieces));
            };
            pieces.push(Piece::Text(before.to_string()));
            if size > max_literal {
                if non_sync {
                    // The client is already sending the data: the only way out is to hang up.
                    self.line("* BYE Literal too large");
                    self.flush().await?;
                    return Ok(None);
                }
                let tag = match pieces.first() {
                    Some(Piece::Text(t)) => t.split(' ').next().unwrap_or("*").to_string(),
                    _ => "*".to_string(),
                };
                self.line(&format!("{tag} NO [TOOBIG] Message exceeds the size limit"));
                self.flush().await?;
                return Ok(Some(vec![]));
            }
            if !non_sync {
                self.line("+ Ready for literal data");
                self.flush().await?;
            }
            let mut data = vec![0u8; size];
            match tokio::time::timeout(IDLE_TIMEOUT, self.io.read_exact(&mut data)).await {
                Ok(Ok(_)) => pieces.push(Piece::Literal(data)),
                _ => return Ok(None),
            }
        }
    }

    async fn dispatch(&mut self, name: &str, args: &[Token]) -> Res {
        match name {
            "CAPABILITY" => {
                let caps = self.capabilities();
                self.line(&format!("* CAPABILITY {caps}"));
                return Ok("CAPABILITY completed".into());
            }
            "NOOP" | "CHECK" => return Ok(format!("{name} completed")),
            "ID" => {
                self.line(&format!("* ID (\"name\" \"Mailcove\" \"version\" \"{}\")", env!("CARGO_PKG_VERSION")));
                return Ok("ID completed".into());
            }
            "LOGOUT" => {
                self.line("* BYE Mailcove IMAP signing off");
                return Ok("LOGOUT completed".into());
            }
            _ => {}
        }
        if self.inbox.is_none() {
            return match name {
                "STARTTLS" if self.tls.is_some() && !self.secure => Ok("Begin TLS negotiation now".into()),
                "STARTTLS" => Err(bad("STARTTLS is not available")),
                "LOGIN" => self.login(args).await,
                "AUTHENTICATE" => self.authenticate_command(args).await,
                _ => Err(bad("Log in first")),
            };
        }
        match name {
            "LOGIN" | "AUTHENTICATE" | "STARTTLS" => Err(bad("Already logged in")),
            "SELECT" => self.select(args, false).await,
            "EXAMINE" => self.select(args, true).await,
            "CREATE" => self.create(args).await,
            "DELETE" => self.delete(args).await,
            "RENAME" => self.rename(args).await,
            "SUBSCRIBE" | "UNSUBSCRIBE" => Ok(format!("{name} completed")),
            "LIST" => self.list(args, "LIST").await,
            "LSUB" => self.list(args, "LSUB").await,
            "STATUS" => self.status(args).await,
            "NAMESPACE" => {
                self.line("* NAMESPACE ((\"\" \"/\")) NIL NIL");
                Ok("NAMESPACE completed".into())
            }
            "APPEND" => self.append(args).await,
            "IDLE" => self.idle().await,
            _ if self.selected.is_none() => Err(bad("Select a folder first")),
            "CLOSE" => {
                if self.selected.as_ref().map(|s| !s.read_only).unwrap_or(false) {
                    self.expunge(None, true).await?;
                }
                self.selected = None;
                Ok("CLOSE completed".into())
            }
            "UNSELECT" => {
                self.selected = None;
                Ok("UNSELECT completed".into())
            }
            "EXPUNGE" => self.expunge(None, false).await.map(|_| "EXPUNGE completed".into()),
            "FETCH" => self.fetch(args, false).await,
            "STORE" => self.store(args, false).await,
            "SEARCH" => self.search(args, false).await,
            "COPY" => self.copy(args, false, false).await,
            "MOVE" => self.copy(args, false, true).await,
            "UID" => {
                let sub = args.first().and_then(Token::atom).map(str::to_ascii_uppercase).unwrap_or_default();
                let args = args.get(1..).unwrap_or_default();
                match sub.as_str() {
                    "FETCH" => self.fetch(args, true).await,
                    "STORE" => self.store(args, true).await,
                    "SEARCH" => self.search(args, true).await,
                    "COPY" => self.copy(args, true, false).await,
                    "MOVE" => self.copy(args, true, true).await,
                    "EXPUNGE" => {
                        let set = args.first().and_then(Token::atom).and_then(SeqSet::parse).ok_or_else(|| bad("Invalid UID set"))?;
                        self.expunge(Some(&set), false).await.map(|_| "UID EXPUNGE completed".into())
                    }
                    _ => Err(bad("Unknown UID command")),
                }
            }
            _ => Err(bad("Unknown command")),
        }
    }

    // ---- authentication -------------------------------------------------------------------

    async fn login(&mut self, args: &[Token]) -> Res {
        if !self.auth_allowed() {
            return Err(no("[PRIVACYREQUIRED] Encryption is required to log in"));
        }
        let (Some(user), Some(password)) = (args.first().and_then(Token::text), args.get(1).and_then(Token::text)) else {
            return Err(bad("Syntax: LOGIN user password"));
        };
        self.finish_login(&user, &password).await
    }

    async fn authenticate_command(&mut self, args: &[Token]) -> Res {
        if !self.auth_allowed() {
            return Err(no("[PRIVACYREQUIRED] Encryption is required to log in"));
        }
        if !args.first().and_then(Token::atom).map(|m| m.eq_ignore_ascii_case("PLAIN")).unwrap_or(false) {
            return Err(no("Unsupported authentication mechanism"));
        }
        let response = match args.get(1).and_then(Token::text) {
            Some(initial) => initial,
            None => {
                self.line("+ ");
                self.flush().await?;
                read_line(&mut self.io, IDLE_TIMEOUT).await.ok_or(Fail::Closed)?
            }
        };
        if response == "*" {
            return Err(bad("Authentication cancelled"));
        }
        let decoded = STANDARD.decode(response.trim()).ok();
        let credentials = decoded.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).and_then(|text| {
            let mut fields = text.split('\0');
            let _authzid = fields.next()?;
            Some((fields.next()?.to_string(), fields.next()?.to_string()))
        });
        let Some((user, password)) = credentials else { return Err(bad("Cannot decode the response")) };
        self.finish_login(&user, &password).await
    }

    async fn finish_login(&mut self, user: &str, password: &str) -> Res {
        match self.check_credentials(user, password).await {
            Some(inbox) => {
                tracing::debug!(peer = %self.peer, inbox = %inbox.slug, "IMAP login");
                self.inbox = Some(inbox);
                Ok(format!("[CAPABILITY {}] Logged in", self.capabilities()))
            }
            None => {
                self.auth_failures += 1;
                tracing::info!(peer = %self.peer, "IMAP authentication failed");
                tokio::time::sleep(Duration::from_millis(500)).await;
                if self.auth_failures >= MAX_AUTH_FAILURES {
                    self.line("* BYE Too many authentication failures");
                    return Err(Fail::Closed);
                }
                Err(no("[AUTHENTICATIONFAILED] Invalid credentials"))
            }
        }
    }

    /// An inbox is opened with its SMTP credentials. On an instance without login (local mode),
    /// an inbox that has no credentials is opened with its slug (`inbox` or `project/inbox`) and
    /// any password.
    async fn check_credentials(&self, user: &str, password: &str) -> Option<InboxRow> {
        let db = &self.state.db;
        if let Some(inbox) = inboxes::by_smtp_username(db, user).await.ok().flatten() {
            let hash = inbox.smtp_password_hash.clone()?;
            let password = password.to_string();
            let ok = tokio::task::spawn_blocking(move || crypto::verify_password(&password, &hash)).await.unwrap_or(false);
            return ok.then_some(inbox);
        }
        if !self.state.config.auth_enabled() {
            let (project, slug) = user.split_once('/').unwrap_or((projects::DEFAULT_SLUG, user));
            if let Ok(project) = projects::get(db, project).await {
                if let Ok(inbox) = inboxes::get(db, &project.id, slug).await {
                    if inbox.smtp_password_hash.is_none() {
                        return Some(inbox);
                    }
                }
            }
        }
        let password = password.to_string();
        let _ = tokio::task::spawn_blocking(move || crypto::dummy_verify(&password)).await;
        None
    }

    // ---- shared helpers -------------------------------------------------------------------

    fn inbox(&self) -> Result<InboxRow, Fail> {
        self.inbox.clone().ok_or_else(|| bad("Log in first"))
    }

    fn folder_arg(token: Option<&Token>) -> Result<String, Fail> {
        let name = token.and_then(Token::text).ok_or_else(|| bad("Missing folder name"))?;
        Ok(folders::canonical(name.trim_end_matches('/')))
    }

    fn publish(&self, kind: EventKind, inbox: &InboxRow, message_id: Option<String>, data: Option<serde_json::Value>) {
        self.state.events.publish(Event { kind, project_id: inbox.project_id.clone(), inbox_id: Some(inbox.id.clone()), message_id, data });
    }

    /// Tells the UI and the other sessions that a message changed.
    async fn publish_updated(&self, inbox: &InboxRow, id: &str) {
        if let Ok(summary) = messages::get_summary(&self.state.db, id).await {
            self.publish(EventKind::MessageUpdated, inbox, Some(id.to_string()), serde_json::to_value(&summary).ok());
        }
    }

    /// Looks at the events received since the last command: any of them about this inbox means
    /// the selected folder must be read again.
    fn note_events(&mut self) {
        loop {
            let relevant = match self.events.try_recv() {
                Ok(event) => self.concerns_inbox(&event),
                Err(TryRecvError::Lagged(_)) => true,
                Err(_) => break,
            };
            if relevant {
                if let Some(selected) = &mut self.selected {
                    selected.dirty = true;
                }
            }
        }
    }

    fn concerns_inbox(&self, event: &Event) -> bool {
        self.inbox
            .as_ref()
            .map(|i| event.project_id == i.project_id && event.inbox_id.as_deref().map(|id| id == i.id).unwrap_or(true))
            .unwrap_or(false)
    }

    /// Reports messages that appeared in or disappeared from the selected folder.
    async fn sync_mailbox(&mut self) -> Result<(), Fail> {
        self.note_events();
        let Some(inbox) = self.inbox.clone() else { return Ok(()) };
        let Some(selected) = &mut self.selected else { return Ok(()) };
        if !selected.dirty {
            return Ok(());
        }
        selected.dirty = false;
        let Ok(current) = folders::uids(&self.state.db, &inbox.id, &selected.folder).await else { return Ok(()) };
        let mut lines = Vec::new();
        for position in (0..selected.uids.len()).rev() {
            if current.binary_search(&selected.uids[position]).is_err() {
                selected.uids.remove(position);
                lines.push(format!("* {} EXPUNGE", position + 1));
            }
        }
        let known = selected.uids.last().copied().unwrap_or(0);
        let before = selected.uids.len();
        selected.uids.extend(current.into_iter().filter(|uid| *uid > known));
        if selected.uids.len() != before {
            lines.push(format!("* {} EXISTS", selected.uids.len()));
        }
        for line in lines {
            self.line(&line);
        }
        Ok(())
    }

    /// Messages designated by a sequence set, as `(sequence number, UID)`.
    fn targets(&self, token: Option<&Token>, by_uid: bool) -> Result<Vec<(u32, i64)>, Fail> {
        let set = token.and_then(Token::atom).and_then(SeqSet::parse).ok_or_else(|| bad("Invalid message set"))?;
        let selected = self.selected.as_ref().ok_or_else(|| bad("Select a folder first"))?;
        let last_seq = selected.uids.len() as u32;
        let last_uid = selected.uids.last().copied().unwrap_or(0) as u32;
        Ok(selected
            .uids
            .iter()
            .enumerate()
            .map(|(i, uid)| (i as u32 + 1, *uid))
            .filter(|(seq, uid)| if by_uid { set.contains(*uid as u32, last_uid) } else { set.contains(*seq, last_seq) })
            .collect())
    }

    async fn metas(&self, inbox: &InboxRow, folder: &str, targets: &[(u32, i64)]) -> Result<HashMap<i64, Meta>, Fail> {
        let lo = targets.iter().map(|t| t.1).min().unwrap_or(0);
        let hi = targets.iter().map(|t| t.1).max().unwrap_or(0);
        Ok(folders::metas(&self.state.db, &inbox.id, folder, lo, hi).await?.into_iter().map(|m| (m.uid, m)).collect())
    }

    fn selected_folder(&self) -> Result<(String, bool), Fail> {
        self.selected.as_ref().map(|s| (s.folder.clone(), s.read_only)).ok_or_else(|| bad("Select a folder first"))
    }

    // ---- folders --------------------------------------------------------------------------

    async fn select(&mut self, args: &[Token], read_only: bool) -> Res {
        let inbox = self.inbox()?;
        let name = Self::folder_arg(args.first())?;
        self.selected = None;
        let db = self.state.db.clone();
        if !folders::exists(&db, &inbox.id, &name).await? {
            return Err(no("[NONEXISTENT] No such folder"));
        }
        let folder = folders::ensure(&db, &inbox.id, &name).await?;
        let uids = folders::uids(&db, &inbox.id, &name).await?;
        let first_unseen = folders::first_unseen(&db, &inbox.id, &name).await?;
        self.line("* FLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft)");
        self.line(if read_only {
            "* OK [PERMANENTFLAGS ()] Read-only folder"
        } else {
            "* OK [PERMANENTFLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft \\*)] Flags permitted"
        });
        self.line(&format!("* {} EXISTS", uids.len()));
        self.line("* 0 RECENT");
        if let Some(position) = first_unseen.and_then(|uid| uids.binary_search(&uid).ok()) {
            self.line(&format!("* OK [UNSEEN {}] First unseen message", position + 1));
        }
        self.line(&format!("* OK [UIDVALIDITY {}] UIDs valid", folder.uid_validity));
        self.line(&format!("* OK [UIDNEXT {}] Predicted next UID", folder.uid_next));
        self.selected = Some(Selected { folder: name, read_only, uids, dirty: false });
        Ok(if read_only { "[READ-ONLY] EXAMINE completed".into() } else { "[READ-WRITE] SELECT completed".into() })
    }

    async fn create(&mut self, args: &[Token]) -> Res {
        let inbox = self.inbox()?;
        let name = Self::folder_arg(args.first())?;
        if folders::exists(&self.state.db, &inbox.id, &name).await? {
            return Err(no("[ALREADYEXISTS] This folder already exists"));
        }
        folders::create(&self.state.db, &inbox.id, &name).await?;
        Ok("CREATE completed".into())
    }

    async fn delete(&mut self, args: &[Token]) -> Res {
        let inbox = self.inbox()?;
        let name = Self::folder_arg(args.first())?;
        if name == INBOX {
            return Err(no("INBOX cannot be deleted"));
        }
        if !folders::exists(&self.state.db, &inbox.id, &name).await? {
            return Err(no("[NONEXISTENT] No such folder"));
        }
        folders::delete(&self.state.db, &inbox.id, &name).await?;
        if self.selected.as_ref().map(|s| s.folder == name).unwrap_or(false) {
            self.selected = None;
        }
        self.publish(EventKind::MessagesCleared, &inbox, None, None);
        Ok("DELETE completed".into())
    }

    async fn rename(&mut self, args: &[Token]) -> Res {
        let inbox = self.inbox()?;
        let from = Self::folder_arg(args.first())?;
        let to = Self::folder_arg(args.get(1))?;
        if from == INBOX {
            return Err(no("INBOX cannot be renamed"));
        }
        if !folders::exists(&self.state.db, &inbox.id, &from).await? {
            return Err(no("[NONEXISTENT] No such folder"));
        }
        if folders::exists(&self.state.db, &inbox.id, &to).await? {
            return Err(no("[ALREADYEXISTS] This folder already exists"));
        }
        folders::rename(&self.state.db, &inbox.id, &from, &to).await?;
        if let Some(selected) = &mut self.selected {
            if selected.folder == from {
                selected.folder = to;
            }
        }
        self.publish(EventKind::MessagesCleared, &inbox, None, None);
        Ok("RENAME completed".into())
    }

    async fn list(&mut self, args: &[Token], command: &str) -> Res {
        let inbox = self.inbox()?;
        let mut args = args;
        let mut special_only = false;
        // `LIST (SPECIAL-USE) "" "*"`: selection options come first.
        if args.first() == Some(&Token::Open) {
            let (options, rest) = lex::take_list(args).ok_or_else(|| bad("Invalid LIST options"))?;
            special_only = options.iter().filter_map(Token::atom).any(|o| o.eq_ignore_ascii_case("SPECIAL-USE"));
            args = rest;
        }
        let (Some(reference), Some(pattern)) = (args.first().and_then(Token::text), args.get(1).and_then(Token::text)) else {
            return Err(bad("Syntax: LIST reference pattern"));
        };
        if pattern.is_empty() {
            self.line(&format!("* {command} (\\Noselect) \"/\" \"\""));
            return Ok(format!("{command} completed"));
        }
        let pattern = format!("{reference}{pattern}");
        for name in folders::names(&self.state.db, &inbox.id).await? {
            let special = folders::special_use(&name);
            if !lex::list_match(&pattern, &name) || (special_only && special.is_none()) {
                continue;
            }
            let mut line = format!("* {command} (\\HasNoChildren").into_bytes();
            if let Some(attribute) = special.filter(|_| command == "LIST") {
                line.extend_from_slice(format!(" {attribute}").as_bytes());
            }
            line.extend_from_slice(b") \"/\" ");
            lex::push_string(&mut line, name.as_bytes());
            self.out.extend_from_slice(&line);
            self.out.extend_from_slice(b"\r\n");
        }
        Ok(format!("{command} completed"))
    }

    async fn status(&mut self, args: &[Token]) -> Res {
        let inbox = self.inbox()?;
        let name = Self::folder_arg(args.first())?;
        let (items, _) = lex::take_list(args.get(1..).unwrap_or_default()).ok_or_else(|| bad("Syntax: STATUS folder (items)"))?;
        let db = self.state.db.clone();
        if !folders::exists(&db, &inbox.id, &name).await? {
            return Err(no("[NONEXISTENT] No such folder"));
        }
        let folder = folders::ensure(&db, &inbox.id, &name).await?;
        let (count, unseen) = folders::counts(&db, &inbox.id, &name).await?;
        let mut values = Vec::new();
        for item in items.iter().filter_map(Token::atom) {
            let item = item.to_ascii_uppercase();
            let value = match item.as_str() {
                "MESSAGES" => count,
                "RECENT" => 0,
                "UIDNEXT" => folder.uid_next,
                "UIDVALIDITY" => folder.uid_validity,
                "UNSEEN" => unseen,
                _ => return Err(bad("Unknown STATUS item")),
            };
            values.push(format!("{item} {value}"));
        }
        let mut line = b"* STATUS ".to_vec();
        lex::push_string(&mut line, name.as_bytes());
        line.extend_from_slice(format!(" ({})", values.join(" ")).as_bytes());
        self.out.extend_from_slice(&line);
        self.out.extend_from_slice(b"\r\n");
        Ok("STATUS completed".into())
    }

    // ---- messages -------------------------------------------------------------------------

    async fn fetch(&mut self, args: &[Token], by_uid: bool) -> Res {
        let inbox = self.inbox()?;
        let (folder, read_only) = self.selected_folder()?;
        let targets = self.targets(args.first(), by_uid)?;
        let (list, _) = lex::take_list(args.get(1..).unwrap_or_default()).ok_or_else(|| bad("Missing FETCH items"))?;
        let mut items = fetch::parse_items(list).ok_or_else(|| bad("Invalid FETCH items"))?;
        if by_uid && !items.contains(&Item::Uid) {
            items.insert(0, Item::Uid);
        }
        let needs_raw = items.iter().any(Item::needs_raw);
        let sets_seen = !read_only && items.iter().any(Item::sets_seen);
        let metas = self.metas(&inbox, &folder, &targets).await?;
        for (seq, uid) in targets {
            let Some(meta) = metas.get(&uid) else { continue };
            let raw = if needs_raw {
                match messages::raw(&self.state.db, &meta.id).await {
                    Ok(raw) => Some(raw),
                    // Deleted since the folder was read: reported at the next command.
                    Err(_) => continue,
                }
            } else {
                None
            };
            let mut flags = meta.flags();
            let mut report_flags = false;
            if sets_seen && !flags.seen {
                flags.seen = true;
                folders::set_flags(&self.state.db, &meta.id, flags, &meta.keywords()).await?;
                self.publish_updated(&inbox, &meta.id).await;
                report_flags = !items.contains(&Item::Flags);
            }
            self.out.extend_from_slice(format!("* {seq} FETCH (").as_bytes());
            let rendered = fetch::render(&items, meta, flags, raw.as_deref());
            self.out.extend_from_slice(&rendered);
            if report_flags {
                self.out.extend_from_slice(format!(" FLAGS {}", fetch::flags_text(flags, &meta.keywords())).as_bytes());
            }
            self.out.extend_from_slice(b")\r\n");
            if self.out.len() > FLUSH_THRESHOLD {
                self.flush().await?;
            }
        }
        Ok(if by_uid { "UID FETCH completed".into() } else { "FETCH completed".into() })
    }

    async fn store(&mut self, args: &[Token], by_uid: bool) -> Res {
        let inbox = self.inbox()?;
        let (folder, read_only) = self.selected_folder()?;
        if read_only {
            return Err(no("[READ-ONLY] The folder is open read-only"));
        }
        let targets = self.targets(args.first(), by_uid)?;
        let operation =
            args.get(1).and_then(Token::atom).map(str::to_ascii_uppercase).ok_or_else(|| bad("Syntax: STORE set FLAGS (flags)"))?;
        let (operation, silent) = match operation.strip_suffix(".SILENT") {
            Some(base) => (base.to_string(), true),
            None => (operation, false),
        };
        let rest = args.get(2..).unwrap_or_default();
        let list = if rest.first() == Some(&Token::Open) { lex::take_list(rest).ok_or_else(|| bad("Invalid flag list"))?.0 } else { rest };
        let (system, keywords) = flag_names(list);
        let metas = self.metas(&inbox, &folder, &targets).await?;
        for (seq, uid) in targets {
            let Some(meta) = metas.get(&uid) else { continue };
            let mut flags = meta.flags();
            let mut tags = meta.keywords();
            match operation.as_str() {
                "FLAGS" => {
                    flags = Flags::default();
                    apply_system(&mut flags, &system, true);
                    // Tags that cannot be IMAP keywords are invisible to the client: keep them.
                    tags.retain(|t| !lex::is_keyword(t));
                    tags.extend(keywords.iter().cloned());
                }
                "+FLAGS" => {
                    apply_system(&mut flags, &system, true);
                    for keyword in &keywords {
                        if !tags.iter().any(|t| t.eq_ignore_ascii_case(keyword)) {
                            tags.push(keyword.clone());
                        }
                    }
                }
                "-FLAGS" => {
                    apply_system(&mut flags, &system, false);
                    tags.retain(|t| !keywords.iter().any(|k| k.eq_ignore_ascii_case(t)));
                }
                _ => return Err(bad("Syntax: STORE set FLAGS (flags)")),
            }
            tags.truncate(MAX_KEYWORDS);
            if flags != meta.flags() || tags != meta.keywords() {
                folders::set_flags(&self.state.db, &meta.id, flags, &tags).await?;
                self.publish_updated(&inbox, &meta.id).await;
            }
            if !silent {
                let uid_part = if by_uid { format!(" UID {uid}") } else { String::new() };
                self.line(&format!("* {seq} FETCH (FLAGS {}{uid_part})", fetch::flags_text(flags, &tags)));
            }
        }
        Ok(if by_uid { "UID STORE completed".into() } else { "STORE completed".into() })
    }

    async fn search(&mut self, args: &[Token], by_uid: bool) -> Res {
        let inbox = self.inbox()?;
        let (folder, _) = self.selected_folder()?;
        let key = match search::parse(args) {
            Ok(key) => key,
            Err(search::ParseError::Charset) => return Err(no("[BADCHARSET (UTF-8)] Unsupported charset")),
            Err(search::ParseError::Syntax) => return Err(bad("Invalid search criteria")),
        };
        let known = self.selected.as_ref().map(|s| s.uids.clone()).unwrap_or_default();
        let (last_seq, last_uid) = (known.len() as u32, known.last().copied().unwrap_or(0) as u32);
        let mut hits = Vec::new();
        for meta in folders::metas(&self.state.db, &inbox.id, &folder, 0, i64::MAX).await? {
            let Ok(position) = known.binary_search(&meta.uid) else { continue };
            let seq = position as u32 + 1;
            let matched = match key.matches(&Target { meta: &meta, seq, last_seq, last_uid, content: None }) {
                Some(decided) => decided,
                None => {
                    let Ok(raw) = messages::raw(&self.state.db, &meta.id).await else { continue };
                    let content = Content::new(&raw);
                    key.matches(&Target { meta: &meta, seq, last_seq, last_uid, content: Some(&content) }).unwrap_or(false)
                }
            };
            if matched {
                hits.push(if by_uid { meta.uid.to_string() } else { seq.to_string() });
            }
        }
        let mut line = "* SEARCH".to_string();
        for hit in hits {
            line.push(' ');
            line.push_str(&hit);
        }
        self.line(&line);
        Ok(if by_uid { "UID SEARCH completed".into() } else { "SEARCH completed".into() })
    }

    /// Removes the messages marked `\Deleted` (only those in `only`, for UID EXPUNGE).
    async fn expunge(&mut self, only: Option<&SeqSet>, silent: bool) -> Result<(), Fail> {
        let inbox = self.inbox()?;
        let (folder, read_only) = self.selected_folder()?;
        if read_only {
            return Err(no("[READ-ONLY] The folder is open read-only"));
        }
        let metas = folders::metas(&self.state.db, &inbox.id, &folder, 0, i64::MAX).await?;
        let last_uid = metas.last().map(|m| m.uid).unwrap_or(0) as u32;
        for meta in metas.into_iter().filter(|m| m.is_deleted) {
            if only.map(|set| !set.contains(meta.uid as u32, last_uid)).unwrap_or(false) {
                continue;
            }
            self.remove_message(&inbox, &meta, silent).await?;
        }
        Ok(())
    }

    /// Deletes a message and drops it from the sequence numbers of this session.
    async fn remove_message(&mut self, inbox: &InboxRow, meta: &Meta, silent: bool) -> Result<(), Fail> {
        messages::delete(&self.state.db, &meta.id).await?;
        self.publish(EventKind::MessageDeleted, inbox, Some(meta.id.clone()), None);
        let position = self.selected.as_mut().and_then(|selected| {
            let position = selected.uids.binary_search(&meta.uid).ok()?;
            selected.uids.remove(position);
            Some(position)
        });
        if let Some(position) = position.filter(|_| !silent) {
            self.line(&format!("* {} EXPUNGE", position + 1));
        }
        Ok(())
    }

    async fn copy(&mut self, args: &[Token], by_uid: bool, moving: bool) -> Res {
        let inbox = self.inbox()?;
        let (folder, read_only) = self.selected_folder()?;
        if moving && read_only {
            return Err(no("[READ-ONLY] The folder is open read-only"));
        }
        let targets = self.targets(args.first(), by_uid)?;
        let destination = Self::folder_arg(args.get(1))?;
        let db = self.state.db.clone();
        if !folders::exists(&db, &inbox.id, &destination).await? {
            return Err(no("[TRYCREATE] No such folder"));
        }
        let validity = folders::ensure(&db, &inbox.id, &destination).await?.uid_validity;
        let metas = self.metas(&inbox, &folder, &targets).await?;
        let (mut source_uids, mut new_uids) = (Vec::new(), Vec::new());
        for (_, uid) in targets {
            let Some(meta) = metas.get(&uid) else { continue };
            let (Ok(row), Ok(raw)) = (messages::get_row(&db, &meta.id).await, messages::raw(&db, &meta.id).await) else { continue };
            let envelope_to: Vec<String> = serde_json::from_str(&row.envelope_to).unwrap_or_default();
            let keywords = meta.keywords();
            let copied = messages::insert(
                &db,
                messages::Incoming {
                    project_id: &inbox.project_id,
                    inbox_id: &inbox.id,
                    envelope_from: &row.envelope_from,
                    envelope_to: &envelope_to,
                    remote_addr: &row.remote_addr,
                    smtp_username: row.smtp_username.as_deref(),
                    raw: &raw,
                    parsed: &parse::index(&raw),
                    placement: Placement {
                        folder: &destination,
                        flags: meta.flags(),
                        keywords: &keywords,
                        received_at: Some(meta.received_at),
                    },
                },
            )
            .await?;
            source_uids.push(uid);
            new_uids.push(copied.uid);
            if moving {
                self.remove_message(&inbox, meta, false).await?;
            }
        }
        self.publish(EventKind::MessagesCleared, &inbox, None, None);
        let command = match (by_uid, moving) {
            (false, false) => "COPY",
            (false, true) => "MOVE",
            (true, false) => "UID COPY",
            (true, true) => "UID MOVE",
        };
        if source_uids.is_empty() {
            return Ok(format!("{command} completed"));
        }
        let code = format!("[COPYUID {validity} {} {}]", lex::uid_set(&source_uids), lex::uid_set(&new_uids));
        if moving {
            // The response code goes in an untagged OK, before the EXPUNGE lines (RFC 6851).
            let expunges = std::mem::take(&mut self.out);
            self.line(&format!("* OK {code} Moved"));
            self.out.extend_from_slice(&expunges);
            Ok(format!("{command} completed"))
        } else {
            Ok(format!("{code} {command} completed"))
        }
    }

    async fn append(&mut self, args: &[Token]) -> Res {
        let inbox = self.inbox()?;
        let folder = Self::folder_arg(args.first())?;
        let mut rest = args.get(1..).unwrap_or_default();
        let mut flags = Flags::default();
        let mut keywords = Vec::new();
        if rest.first() == Some(&Token::Open) {
            let (list, after) = lex::take_list(rest).ok_or_else(|| bad("Invalid flag list"))?;
            let (system, words) = flag_names(list);
            apply_system(&mut flags, &system, true);
            keywords = words;
            rest = after;
        }
        let received_at = match rest {
            [date, _] => {
                let text = date.text().ok_or_else(|| bad("Invalid date"))?;
                let parsed = chrono::DateTime::parse_from_str(text.trim(), "%d-%b-%Y %H:%M:%S %z").map_err(|_| bad("Invalid date"))?;
                Some(parsed.timestamp_millis())
            }
            _ => None,
        };
        let Some(Token::Str(raw)) = rest.last() else { return Err(bad("Syntax: APPEND folder [flags] [date] message")) };
        if raw.is_empty() {
            return Err(no("Empty message"));
        }
        if !folders::exists(&self.state.db, &inbox.id, &folder).await? {
            return Err(no("[TRYCREATE] No such folder"));
        }
        let indexed = parse::index(raw);
        let envelope = Envelope {
            from: indexed.from.as_ref().map(|f| f.address.clone()).unwrap_or_default(),
            to: vec![],
            remote_addr: self.peer.ip().to_string(),
            auth_inbox: None,
            smtp_username: None,
        };
        let placement = Placement { folder: &folder, flags, keywords: &keywords, received_at };
        let summary = ingest::store_in(&self.state, &inbox, &envelope, raw, &indexed, placement).await?;
        let validity = folders::ensure(&self.state.db, &inbox.id, &folder).await?.uid_validity;
        if let Some(selected) = &mut self.selected {
            selected.dirty = true;
        }
        Ok(format!("[APPENDUID {validity} {}] APPEND completed", summary.uid))
    }

    /// Waits for `DONE`, reporting new and removed messages as they happen.
    async fn idle(&mut self) -> Res {
        self.line("+ idling");
        self.flush().await?;
        let mut buffer = Vec::new();
        loop {
            tokio::select! {
                read = tokio::time::timeout(IDLE_TIMEOUT, self.io.read_until(b'\n', &mut buffer)) => {
                    match read {
                        Ok(Ok(n)) if n > 0 && buffer.len() < MAX_LINE as usize => {}
                        _ => return Err(Fail::Closed),
                    }
                    if !buffer.ends_with(b"\n") {
                        continue;
                    }
                    let done = String::from_utf8_lossy(&buffer).trim().eq_ignore_ascii_case("DONE");
                    return if done { Ok("IDLE completed".into()) } else { Err(bad("Expected DONE")) };
                }
                event = self.events.recv() => {
                    let relevant = match event {
                        Ok(event) => self.concerns_inbox(&event),
                        Err(broadcast::error::RecvError::Lagged(_)) => true,
                        Err(broadcast::error::RecvError::Closed) => return Err(Fail::Closed),
                    };
                    if relevant {
                        if let Some(selected) = &mut self.selected {
                            selected.dirty = true;
                        }
                        self.sync_mailbox().await?;
                        self.flush().await?;
                    }
                }
            }
        }
    }
}
