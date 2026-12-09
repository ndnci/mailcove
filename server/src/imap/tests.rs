//! End-to-end IMAP tests: a raw client checking the exact protocol exchange, and `async-imap`
//! replaying what a real application does.

use std::net::SocketAddr;
use std::time::Duration;

use axum::http::StatusCode;
use axum::Router;
use futures_util::TryStreamExt;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use crate::config::Mode;
use crate::smtp::client::{self, Outgoing};
use crate::tests::{boot_with_imap, call, get, json_req};

const TIMEOUT: Duration = Duration::from_secs(10);

/// Minimal IMAP client: sends tagged commands and returns everything up to the tagged reply.
struct Client {
    io: BufReader<TcpStream>,
    count: u32,
}

impl Client {
    async fn connect(addr: SocketAddr) -> Self {
        let mut client = Self { io: BufReader::new(TcpStream::connect(addr).await.unwrap()), count: 0 };
        let greeting = client.read_line().await;
        assert!(greeting.starts_with("* OK [CAPABILITY IMAP4rev1"), "{greeting}");
        client
    }

    async fn read_line(&mut self) -> String {
        let mut line = String::new();
        tokio::time::timeout(TIMEOUT, self.io.read_line(&mut line)).await.expect("server answered in time").unwrap();
        line
    }

    async fn write(&mut self, text: &str) {
        self.io.get_mut().write_all(text.as_bytes()).await.unwrap();
    }

    async fn read_until_tagged(&mut self, tag: &str) -> String {
        let mut out = String::new();
        loop {
            let line = self.read_line().await;
            assert!(!line.is_empty(), "connection closed, got so far: {out}");
            let done = line.starts_with(&format!("{tag} "));
            out.push_str(&line);
            if done {
                return out;
            }
        }
    }

    async fn cmd(&mut self, command: &str) -> String {
        self.count += 1;
        let tag = format!("a{}", self.count);
        self.write(&format!("{tag} {command}\r\n")).await;
        self.read_until_tagged(&tag).await
    }

    /// Sends a command ending with a synchronizing literal.
    async fn cmd_literal(&mut self, command: &str, data: &str) -> String {
        self.count += 1;
        let tag = format!("a{}", self.count);
        self.write(&format!("{tag} {command} {{{}}}\r\n", data.len())).await;
        let go = self.read_line().await;
        assert!(go.starts_with('+'), "{go}");
        self.write(&format!("{data}\r\n")).await;
        self.read_until_tagged(&tag).await
    }
}

fn ok(response: &str) -> bool {
    response.lines().last().map(|l| l.split(' ').nth(1) == Some("OK")).unwrap_or(false)
}

/// Creates an inbox with credentials; returns `(slug, username, password)`.
async fn inbox_with_credentials(router: &Router, name: &str) -> (String, String, String) {
    let (status, created, _) = call(
        router,
        json_req(
            "POST",
            "/api/v1/projects/default/inboxes",
            json!({ "temporary": true, "name": name, "with_credentials": true }),
            None,
            false,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
    (text(&created["inbox"]["slug"]), text(&created["credentials"]["username"]), text(&created["credentials"]["password"]))
}

async fn deliver(smtp: SocketAddr, credentials: Option<(&str, &str)>, subject: &str, body: &str) {
    let to = vec!["bob@example.test".to_string()];
    let data = format!("From: Ada <ada@example.test>\r\nTo: bob@example.test\r\nSubject: {subject}\r\nMessage-ID: <{subject}@example.test>\r\n\r\n{body}\r\n");
    client::send(&smtp.to_string(), Outgoing { from: "ada@example.test", to: &to, data: data.as_bytes(), credentials }).await.unwrap();
}

#[tokio::test]
async fn read_search_flags_and_expunge() {
    let (_state, smtp, imap, router) = boot_with_imap(Mode::Local).await;
    let (slug, user, pass) = inbox_with_credentials(&router, "reader").await;
    deliver(smtp, Some((&user, &pass)), "first", "The first body").await;
    deliver(smtp, Some((&user, &pass)), "second", "The second body").await;

    let mut c = Client::connect(imap).await;
    assert!(c.cmd("SELECT INBOX").await.contains("BAD"));
    let refused = c.cmd(&format!("LOGIN {user} wrong-password")).await;
    assert!(refused.contains("NO [AUTHENTICATIONFAILED]"), "{refused}");
    assert!(ok(&c.cmd(&format!("LOGIN {user} {pass}")).await));

    let list = c.cmd("LIST \"\" \"*\"").await;
    assert!(list.contains("\"INBOX\"") && list.contains("\\Drafts) \"/\" \"Drafts\"") && list.contains("\\Sent) \"/\" \"Sent\""), "{list}");
    let status = c.cmd("STATUS INBOX (MESSAGES UNSEEN UIDNEXT)").await;
    assert!(status.contains("(MESSAGES 2 UNSEEN 2 UIDNEXT 3)"), "{status}");

    let examined = c.cmd("EXAMINE INBOX").await;
    assert!(examined.contains("* 2 EXISTS") && examined.contains("[UNSEEN 1]") && examined.contains("[READ-ONLY]"), "{examined}");
    let found = c.cmd("UID SEARCH SUBJECT \"second\" UNSEEN").await;
    assert!(found.contains("* SEARCH 2\r\n"), "{found}");
    assert!(c.cmd("UID SEARCH TEXT \"first body\"").await.contains("* SEARCH 1\r\n"));
    assert!(c.cmd("SEARCH HEADER Message-ID \"<second@example.test>\"").await.contains("* SEARCH 2\r\n"));
    assert!(c.cmd("SEARCH CHARSET UTF-8 FROM \"ada\" SINCE 1-Jan-2020").await.contains("* SEARCH 1 2\r\n"));

    let summaries = c.cmd("UID FETCH 1:* (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT)])").await;
    assert!(summaries.contains("* 1 FETCH (UID 1 FLAGS () RFC822.SIZE ") && summaries.contains("Subject: second"), "{summaries}");
    // Reading with PEEK leaves the message unread, also for the API.
    let body = c.cmd("UID FETCH 2 (UID BODY.PEEK[])").await;
    assert!(body.contains("The second body"), "{body}");
    let (_, page, _) = call(&router, get(&format!("/api/v1/projects/default/messages?inbox={slug}"))).await;
    assert_eq!((page["total"].as_i64(), page["unread"].as_i64()), (Some(2), Some(2)), "{page}");
    // A read-only folder refuses flag changes.
    assert!(c.cmd("UID STORE 2 +FLAGS (\\Seen)").await.contains("NO [READ-ONLY]"));

    assert!(c.cmd("SELECT INBOX").await.contains("[READ-WRITE]"));
    assert!(ok(&c.cmd("UID STORE 2 +FLAGS.SILENT (\\Seen)").await));
    let stored = c.cmd("STORE 1 +FLAGS (\\Flagged urgent)").await;
    assert!(stored.contains("* 1 FETCH (FLAGS (\\Flagged urgent))"), "{stored}");
    let (_, page, _) = call(&router, get(&format!("/api/v1/projects/default/messages?inbox={slug}&order=asc"))).await;
    assert_eq!(page["unread"], 1, "{page}");
    assert_eq!(page["items"][0]["is_starred"], true);
    assert_eq!(page["items"][0]["tags"][0], "urgent");
    assert_eq!(page["items"][1]["is_read"], true);

    // BODY[] without PEEK marks the message read and says so.
    let read = c.cmd("FETCH 1 BODY[TEXT]").await;
    assert!(read.contains("The first body") && read.contains("FLAGS (\\Seen \\Flagged urgent)"), "{read}");

    // A message deleted in the UI disappears at the next command.
    let second = page["items"][1]["id"].as_str().unwrap();
    let res =
        call(&router, axum::http::Request::delete(format!("/api/v1/messages/{second}")).body(axum::body::Body::empty()).unwrap()).await;
    assert_eq!(res.0, StatusCode::NO_CONTENT);
    assert!(c.cmd("NOOP").await.contains("* 2 EXPUNGE"));

    assert!(ok(&c.cmd("STORE 1 +FLAGS.SILENT (\\Deleted)").await));
    assert!(c.cmd("EXPUNGE").await.contains("* 1 EXPUNGE"));
    let (_, page, _) = call(&router, get(&format!("/api/v1/projects/default/messages?inbox={slug}"))).await;
    assert_eq!(page["total"], 0, "{page}");
    assert!(c.cmd("LOGOUT").await.contains("* BYE"));
}

#[tokio::test]
async fn folders_append_move_and_idle() {
    let (_state, smtp, imap, router) = boot_with_imap(Mode::Local).await;
    let (slug, user, pass) = inbox_with_credentials(&router, "writer").await;
    let mut c = Client::connect(imap).await;
    assert!(ok(&c.cmd(&format!("LOGIN \"{user}\" \"{pass}\"")).await));

    // A draft stored by the client is not received mail: nobody waiting for a message wakes up.
    let waiter = {
        let router = router.clone();
        let uri = format!("/api/v1/projects/default/messages/wait?inbox={slug}&timeout=1s");
        tokio::spawn(async move { call(&router, get(&uri)).await })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    let draft = "From: ada@example.test\r\nTo: bob@example.test\r\nSubject: A draft\r\nX-Bragnan-Key: k-1\r\n\r\nNot sent yet.\r\n";
    let appended = c.cmd_literal("APPEND Drafts (\\Draft \\Seen)", draft).await;
    assert!(appended.contains("[APPENDUID ") && appended.contains(" 1] APPEND completed"), "{appended}");
    assert_eq!(waiter.await.unwrap().0, StatusCode::REQUEST_TIMEOUT);

    assert!(c.cmd("EXAMINE Drafts").await.contains("* 1 EXISTS"));
    assert!(c.cmd("UID SEARCH HEADER X-Bragnan-Key \"k-1\"").await.contains("* SEARCH 1\r\n"));
    assert!(c.cmd("UID FETCH 1 (FLAGS)").await.contains("FLAGS (\\Seen \\Draft)"));
    // The API keeps showing captured mail only, unless a folder is asked for.
    let (_, page, _) = call(&router, get(&format!("/api/v1/projects/default/messages?inbox={slug}"))).await;
    assert_eq!(page["total"], 0, "{page}");
    let (_, page, _) = call(&router, get(&format!("/api/v1/projects/default/messages?inbox={slug}&folder=Drafts"))).await;
    assert_eq!((page["total"].as_i64(), page["items"][0]["folder"].as_str()), (Some(1), Some("Drafts")), "{page}");
    let (_, folders, _) = call(&router, get(&format!("/api/v1/projects/default/folders?inbox={slug}"))).await;
    assert_eq!(
        folders,
        json!([{ "name": "INBOX", "message_count": 0, "unread_count": 0 }, { "name": "Drafts", "message_count": 1, "unread_count": 0 }])
    );

    // Folders: create, refuse duplicates and unknown targets.
    assert!(c.cmd("APPEND Nowhere {1+}\r\nx").await.contains("NO [TRYCREATE]"));
    assert!(ok(&c.cmd("CREATE Archive").await));
    assert!(c.cmd("CREATE Archive").await.contains("NO [ALREADYEXISTS]"));
    assert!(c.cmd("DELETE INBOX").await.contains("NO "));
    assert!(c.cmd("LIST \"\" \"A*\"").await.contains("\"Archive\""));

    // IDLE reports a message as it arrives.
    assert!(c.cmd("SELECT INBOX").await.contains("* 0 EXISTS"));
    c.write("i1 IDLE\r\n").await;
    assert!(c.read_line().await.starts_with("+ "));
    deliver(smtp, Some((&user, &pass)), "live", "Arrived while idling").await;
    assert_eq!(c.read_line().await, "* 1 EXISTS\r\n");
    c.write("DONE\r\n").await;
    assert!(ok(&c.read_until_tagged("i1").await));

    // MOVE gives the new UID and removes the message from the folder.
    let moved = c.cmd("UID MOVE 1 Archive").await;
    assert!(moved.contains("* OK [COPYUID ") && moved.contains(" 1 1] Moved") && moved.contains("* 1 EXPUNGE"), "{moved}");
    assert!(c.cmd("STATUS Archive (MESSAGES)").await.contains("(MESSAGES 1)"));
    // Nothing is left to copy: the command succeeds without a COPYUID.
    assert!(c.cmd("COPY 1:* Sent").await.contains(" OK COPY completed"));
    let draft_copy = c.cmd("COPY 1 Nowhere").await;
    assert!(draft_copy.contains("NO [TRYCREATE]"), "{draft_copy}");
    assert!(ok(&c.cmd("RENAME Archive Old").await));
    assert!(c.cmd("STATUS Old (MESSAGES)").await.contains("(MESSAGES 1)"));
    assert!(ok(&c.cmd("DELETE Old").await));
    assert!(c.cmd("SELECT Old").await.contains("NO [NONEXISTENT]"));
}

#[tokio::test]
async fn local_mode_opens_an_inbox_by_its_slug() {
    let (_state, smtp, imap, _router) = boot_with_imap(Mode::Local).await;
    deliver(smtp, None, "hello", "Captured without any account").await;
    let mut c = Client::connect(imap).await;
    assert!(c.cmd("LOGIN nobody anything").await.contains("NO [AUTHENTICATIONFAILED]"));
    assert!(ok(&c.cmd("LOGIN default anything").await));
    assert!(c.cmd("SELECT inbox").await.contains("* 1 EXISTS"));
    let envelope = c.cmd("FETCH 1 (ENVELOPE BODYSTRUCTURE)").await;
    assert!(envelope.contains("ENVELOPE (NIL \"hello\" ((\"Ada\" NIL \"ada\" \"example.test\"))"), "{envelope}");
    assert!(envelope.contains("BODYSTRUCTURE (\"TEXT\" \"PLAIN\""), "{envelope}");
}

#[tokio::test]
async fn staging_mode_needs_inbox_credentials() {
    let (_state, _smtp, imap, _router) = boot_with_imap(Mode::Staging).await;
    let mut c = Client::connect(imap).await;
    assert!(c.cmd("LOGIN default anything").await.contains("NO [AUTHENTICATIONFAILED]"));
    assert!(c.cmd("AUTHENTICATE PLAIN AGRlZmF1bHQAYW55dGhpbmc=").await.contains("NO [AUTHENTICATIONFAILED]"));
    // The third failure closes the connection.
    c.write("a9 LOGIN default anything\r\n").await;
    assert!(c.read_line().await.starts_with("* BYE"));
}

/// The calls an application built on `async-imap` makes: sign in, list folders, search, read
/// without marking read, keep a draft, mark read.
#[tokio::test]
async fn async_imap_client_flow() {
    let (_state, smtp, imap, router) = boot_with_imap(Mode::Local).await;
    let (_slug, user, pass) = inbox_with_credentials(&router, "app").await;
    deliver(smtp, Some((&user, &pass)), "Invoice 42", "Please pay.").await;
    deliver(smtp, Some((&user, &pass)), "Weekly news", "Nothing happened.").await;

    let tcp = TcpStream::connect(imap).await.unwrap();
    let mut client = async_imap::Client::new(tcp);
    client.read_response().await.unwrap().expect("greeting");
    let mut session = client.login(&user, &pass).await.map_err(|(e, _)| e).unwrap();

    let names: Vec<async_imap::types::Name> = session.list(Some(""), Some("*")).await.unwrap().try_collect().await.unwrap();
    let drafts = names.iter().find(|n| n.attributes().contains(&async_imap::types::NameAttribute::Drafts)).expect("a drafts folder");
    assert_eq!(drafts.name(), "Drafts");
    assert!(names.iter().any(|n| n.attributes().contains(&async_imap::types::NameAttribute::Sent)));

    session.examine("INBOX").await.unwrap();
    let uids = session.uid_search("SUBJECT \"invoice\" UNSEEN").await.unwrap();
    assert_eq!(uids.into_iter().collect::<Vec<u32>>(), vec![1]);
    let all = session.uid_search("CHARSET UTF-8 TEXT \"é\"").await.unwrap();
    assert!(all.is_empty());

    let fetches: Vec<async_imap::types::Fetch> = session
        .uid_fetch("1,2", "(UID FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS (FROM TO CC SUBJECT DATE MESSAGE-ID)])")
        .await
        .unwrap()
        .try_collect()
        .await
        .unwrap();
    assert_eq!(fetches.len(), 2);
    let first = fetches.iter().find(|f| f.uid == Some(1)).unwrap();
    assert!(first.size.unwrap() > 0 && first.flags().count() == 0);
    assert!(String::from_utf8_lossy(first.header().unwrap()).contains("Subject: Invoice 42"));

    let bodies: Vec<async_imap::types::Fetch> = session.uid_fetch("1", "(UID BODY.PEEK[])").await.unwrap().try_collect().await.unwrap();
    assert!(String::from_utf8_lossy(bodies[0].body().unwrap()).contains("Please pay."));

    let draft = b"From: app@example.test\r\nSubject: Reply\r\nX-Bragnan-Key: k-7\r\n\r\nDraft body\r\n";
    session.append("Drafts", Some("(\\Draft \\Seen)"), None, draft).await.unwrap();
    session.examine("Drafts").await.unwrap();
    let found = session.uid_search("HEADER X-Bragnan-Key \"k-7\"").await.unwrap();
    assert_eq!(found.len(), 1);

    session.select("INBOX").await.unwrap();
    session.uid_store("1", "+FLAGS.SILENT (\\Seen)").await.unwrap().try_collect::<Vec<_>>().await.unwrap();
    let unseen = session.uid_search("UNSEEN").await.unwrap();
    assert_eq!(unseen.into_iter().collect::<Vec<u32>>(), vec![2]);
    session.logout().await.unwrap();
}
