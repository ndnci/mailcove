use serde::Serialize;
use sqlx::{AssertSqlSafe, FromRow, QueryBuilder, Sqlite};

use crate::db::{new_id, now_ms, opt_rfc3339, to_rfc3339, Db};
use crate::error::{ApiError, ApiResult};
use crate::mail::parse::{self, Attachment, EmailAddress, Header};
use crate::mail::search::Filter;

const SUMMARY_COLUMNS: &str =
    "m.id, m.project_id, m.inbox_id, m.message_id, m.subject, m.from_addr, m.from_name, m.to_addrs, m.cc_addrs, m.bcc_addrs, \
     m.envelope_from, m.envelope_to, m.snippet, m.size, m.attachment_count, m.has_html, m.is_read, m.is_starred, m.tags, m.remote_addr, \
     m.smtp_username, m.sent_at, m.received_at, m.folder, m.uid";

/// The folder holding captured mail. Everything outside IMAP works on this folder unless asked
/// otherwise.
pub const INBOX: &str = "INBOX";

/// IMAP system flags of a message. `seen` and `flagged` are the read and starred states.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    pub seen: bool,
    pub flagged: bool,
    pub answered: bool,
    pub draft: bool,
    pub deleted: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct SummaryRow {
    pub id: String,
    pub project_id: String,
    pub inbox_id: String,
    pub message_id: String,
    pub subject: String,
    pub from_addr: String,
    pub from_name: String,
    pub to_addrs: String,
    pub cc_addrs: String,
    pub bcc_addrs: String,
    pub envelope_from: String,
    pub envelope_to: String,
    pub snippet: String,
    pub size: i64,
    pub attachment_count: i64,
    pub has_html: bool,
    pub is_read: bool,
    pub is_starred: bool,
    pub tags: String,
    pub remote_addr: String,
    pub smtp_username: Option<String>,
    pub sent_at: Option<i64>,
    pub received_at: i64,
    pub folder: String,
    pub uid: i64,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct Summary {
    pub id: String,
    pub project_id: String,
    pub inbox_id: String,
    pub message_id: String,
    pub subject: String,
    pub from: Option<EmailAddress>,
    pub to: Vec<EmailAddress>,
    pub cc: Vec<EmailAddress>,
    pub bcc: Vec<EmailAddress>,
    pub envelope_from: String,
    pub envelope_to: Vec<String>,
    pub snippet: String,
    pub size: i64,
    pub attachment_count: i64,
    pub has_html: bool,
    pub is_read: bool,
    pub is_starred: bool,
    pub tags: Vec<String>,
    pub sent_at: Option<String>,
    pub received_at: String,
    /// IMAP folder: `INBOX` for captured mail.
    #[serde(default)]
    pub folder: String,
    /// IMAP UID of the message inside its folder.
    #[serde(default)]
    pub uid: i64,
}

impl From<SummaryRow> for Summary {
    fn from(r: SummaryRow) -> Self {
        let addrs = |s: &str| serde_json::from_str::<Vec<EmailAddress>>(s).unwrap_or_default();
        Summary {
            from: (!r.from_addr.is_empty() || !r.from_name.is_empty())
                .then(|| EmailAddress { name: r.from_name.clone(), address: r.from_addr.clone() }),
            to: addrs(&r.to_addrs),
            cc: addrs(&r.cc_addrs),
            bcc: addrs(&r.bcc_addrs),
            envelope_to: serde_json::from_str(&r.envelope_to).unwrap_or_default(),
            tags: serde_json::from_str(&r.tags).unwrap_or_default(),
            sent_at: opt_rfc3339(r.sent_at),
            received_at: to_rfc3339(r.received_at),
            id: r.id,
            project_id: r.project_id,
            inbox_id: r.inbox_id,
            message_id: r.message_id,
            subject: r.subject,
            envelope_from: r.envelope_from,
            snippet: r.snippet,
            size: r.size,
            attachment_count: r.attachment_count,
            has_html: r.has_html,
            is_read: r.is_read,
            is_starred: r.is_starred,
            folder: r.folder,
            uid: r.uid,
        }
    }
}

/// Full message as returned by the API and webhooks.
#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub summary: Summary,
    pub reply_to: Vec<EmailAddress>,
    pub headers: Vec<Header>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub attachments: Vec<AttachmentDto>,
    /// http(s) links found in the bodies (handy for magic links in tests).
    pub links: Vec<String>,
    /// Likely one-time codes found in the subject and body.
    pub codes: Vec<String>,
    pub remote_addr: String,
    pub smtp_username: Option<String>,
    pub urls: MessageUrls,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttachmentDto {
    #[serde(flatten)]
    pub meta: Attachment,
    pub url: String,
    /// Base64 content; only present in webhook payloads when enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_base64: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageUrls {
    pub raw: String,
    pub html: String,
    pub ui: String,
}

pub struct Incoming<'a> {
    pub project_id: &'a str,
    pub inbox_id: &'a str,
    pub envelope_from: &'a str,
    pub envelope_to: &'a [String],
    pub remote_addr: &'a str,
    pub smtp_username: Option<&'a str>,
    pub raw: &'a [u8],
    pub parsed: &'a parse::Indexed,
    pub placement: Placement<'a>,
}

/// Where a new message goes. Captured mail uses the default: `INBOX`, no flag, received now.
#[derive(Debug, Clone, Copy)]
pub struct Placement<'a> {
    pub folder: &'a str,
    pub flags: Flags,
    /// Extra tags (IMAP keywords) added to the ones found in the headers.
    pub keywords: &'a [String],
    /// Arrival time in Unix milliseconds; now when absent.
    pub received_at: Option<i64>,
}

impl Default for Placement<'_> {
    fn default() -> Self {
        Self { folder: INBOX, flags: Flags::default(), keywords: &[], received_at: None }
    }
}

/// Stores a message and its search index entry; returns the new summary.
pub async fn insert(db: &Db, m: Incoming<'_>) -> ApiResult<Summary> {
    let id = new_id();
    let p = m.parsed;
    let (from_addr, from_name) = p.from.as_ref().map(|f| (f.address.as_str(), f.name.as_str())).unwrap_or(("", ""));
    let recipients =
        p.to.iter()
            .chain(&p.cc)
            .chain(&p.bcc)
            .map(|a| format!("{} {}", a.name, a.address))
            .chain(m.envelope_to.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ");
    let place = m.placement;
    let mut tags = p.tags.clone();
    for keyword in place.keywords {
        if !tags.contains(keyword) && tags.len() < 20 {
            tags.push(keyword.clone());
        }
    }
    let now = now_ms();
    let mut tx = db.begin().await?;
    // The UID comes from the folder counter, inside the same transaction as the message.
    sqlx::query("INSERT OR IGNORE INTO imap_folders (inbox_id, name, uid_validity, uid_next, created_at) VALUES (?, ?, ?, 1, ?)")
        .bind(m.inbox_id)
        .bind(place.folder)
        .bind(now / 1000)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    let uid: i64 =
        sqlx::query_scalar("UPDATE imap_folders SET uid_next = uid_next + 1 WHERE inbox_id = ? AND name = ? RETURNING uid_next - 1")
            .bind(m.inbox_id)
            .bind(place.folder)
            .fetch_one(&mut *tx)
            .await?;
    let rowid = sqlx::query(
        "INSERT INTO messages (id, project_id, inbox_id, message_id, subject, from_addr, from_name, to_addrs, cc_addrs, bcc_addrs, envelope_from, envelope_to, \
         snippet, size, attachment_count, has_html, tags, remote_addr, smtp_username, sent_at, received_at, raw, \
         folder, uid, is_read, is_starred, is_answered, is_draft, is_deleted) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(m.project_id)
    .bind(m.inbox_id)
    .bind(&p.message_id)
    .bind(&p.subject)
    .bind(from_addr)
    .bind(from_name)
    .bind(serde_json::to_string(&p.to)?)
    .bind(serde_json::to_string(&p.cc)?)
    .bind(serde_json::to_string(&p.bcc)?)
    .bind(m.envelope_from)
    .bind(serde_json::to_string(m.envelope_to)?)
    .bind(&p.snippet)
    .bind(m.raw.len() as i64)
    .bind(p.attachment_count)
    .bind(p.has_html)
    .bind(serde_json::to_string(&tags)?)
    .bind(m.remote_addr)
    .bind(m.smtp_username)
    .bind(p.sent_at)
    .bind(place.received_at.unwrap_or(now))
    .bind(m.raw)
    .bind(place.folder)
    .bind(uid)
    .bind(place.flags.seen)
    .bind(place.flags.flagged)
    .bind(place.flags.answered)
    .bind(place.flags.draft)
    .bind(place.flags.deleted)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    sqlx::query("INSERT INTO messages_fts (rowid, subject, sender, recipients, body, headers) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(rowid)
        .bind(&p.subject)
        .bind(format!("{from_name} {from_addr} {}", m.envelope_from))
        .bind(recipients)
        .bind(&p.search_body)
        .bind(&p.search_headers)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get_summary(db, &id).await
}

/// `SELECT` of one summary by id. Built only from the constant column list, so it is safe SQL.
fn summary_by_id() -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {SUMMARY_COLUMNS} FROM messages m WHERE m.id = ?"))
}

pub async fn get_summary(db: &Db, id: &str) -> ApiResult<Summary> {
    let row = sqlx::query_as::<_, SummaryRow>(summary_by_id())
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("message"))?;
    Ok(row.into())
}

pub async fn get_row(db: &Db, id: &str) -> ApiResult<SummaryRow> {
    sqlx::query_as::<_, SummaryRow>(summary_by_id()).bind(id).fetch_optional(db).await?.ok_or_else(|| ApiError::not_found("message"))
}

pub async fn raw(db: &Db, id: &str) -> ApiResult<Vec<u8>> {
    sqlx::query_scalar("SELECT raw FROM messages WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("message"))
}

/// Builds the full view of a message. `base` is the API prefix used for attachment links
/// (`/api/v1/messages/<id>` or `/api/v1/share/<token>`).
pub fn detail(summary: Summary, raw: &[u8], public_url: &str, base: &str, smtp_username: Option<String>, remote_addr: String) -> Detail {
    let parsed = parse::details(raw);
    let attachments = parsed
        .attachments
        .into_iter()
        .map(|a| AttachmentDto { url: format!("{public_url}{base}/attachments/{}", a.index), meta: a, content_base64: None })
        .collect();
    let urls = MessageUrls {
        raw: format!("{public_url}{base}/raw"),
        html: format!("{public_url}{base}/html"),
        ui: format!("{public_url}/messages/{}", summary.id),
    };
    Detail {
        summary,
        reply_to: parsed.reply_to,
        headers: parsed.headers,
        text: parsed.text,
        html: parsed.html,
        attachments,
        links: parsed.links,
        codes: parsed.codes,
        remote_addr,
        smtp_username,
        urls,
    }
}

pub async fn load_detail(db: &Db, id: &str, public_url: &str) -> ApiResult<Detail> {
    let row = get_row(db, id).await?;
    let raw = raw(db, id).await?;
    let (smtp_username, remote_addr) = (row.smtp_username.clone(), row.remote_addr.clone());
    Ok(detail(row.into(), &raw, public_url, &format!("/api/v1/messages/{id}"), smtp_username, remote_addr))
}

#[derive(Debug, Default)]
pub struct ListQuery {
    pub project_id: String,
    pub inbox_id: Option<String>,
    /// IMAP folder to look into; `INBOX` (the captured mail) when absent.
    pub folder: Option<String>,
    pub filter: Filter,
    /// Only messages received strictly after this message id / time (for waiters).
    pub since_ms: Option<i64>,
    pub limit: i64,
    /// Opaque cursor `<received_at>:<id>` of the last item of the previous page.
    pub cursor: Option<String>,
    pub oldest_first: bool,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub items: Vec<Summary>,
    pub total: i64,
    pub unread: i64,
    pub next_cursor: Option<String>,
}

fn push_filters(qb: &mut QueryBuilder<Sqlite>, q: &ListQuery) {
    qb.push(" WHERE m.project_id = ").push_bind(&q.project_id);
    if let Some(inbox) = &q.inbox_id {
        qb.push(" AND m.inbox_id = ").push_bind(inbox);
    }
    qb.push(" AND m.folder = ").push_bind(q.folder.as_deref().unwrap_or(INBOX));
    let f = &q.filter;
    if let Some(fts) = f.fts_match() {
        qb.push(" AND m.rowid IN (SELECT rowid FROM messages_fts WHERE messages_fts MATCH ").push_bind(fts).push(")");
    }
    if let Some(v) = f.has_attachment {
        qb.push(if v { " AND m.attachment_count > 0" } else { " AND m.attachment_count = 0" });
    }
    if let Some(v) = f.has_html {
        qb.push(" AND m.has_html = ").push_bind(v);
    }
    if let Some(v) = f.is_read {
        qb.push(" AND m.is_read = ").push_bind(v);
    }
    if let Some(v) = f.is_starred {
        qb.push(" AND m.is_starred = ").push_bind(v);
    }
    for tag in &f.tags {
        qb.push(" AND EXISTS (SELECT 1 FROM json_each(m.tags) WHERE value = ").push_bind(tag).push(")");
    }
    if let Some(after) = f.after {
        qb.push(" AND m.received_at >= ").push_bind(after);
    }
    if let Some(before) = f.before {
        qb.push(" AND m.received_at < ").push_bind(before);
    }
    if let Some(since) = q.since_ms {
        qb.push(" AND m.received_at > ").push_bind(since);
    }
}

pub async fn list(db: &Db, q: &ListQuery) -> ApiResult<Page> {
    let limit = q.limit.clamp(1, 500);
    let mut qb = QueryBuilder::<Sqlite>::new(format!("SELECT {SUMMARY_COLUMNS} FROM messages m"));
    push_filters(&mut qb, q);
    if let Some(cursor) = &q.cursor {
        let (ts, id) = cursor.split_once(':').ok_or_else(|| ApiError::bad_request("cursor.invalid", "invalid cursor"))?;
        let ts: i64 = ts.parse().map_err(|_| ApiError::bad_request("cursor.invalid", "invalid cursor"))?;
        let op = if q.oldest_first { ">" } else { "<" };
        qb.push(format!(" AND (m.received_at, m.id) {op} (")).push_bind(ts).push(", ").push_bind(id.to_string()).push(")");
    }
    let dir = if q.oldest_first { "ASC" } else { "DESC" };
    qb.push(format!(" ORDER BY m.received_at {dir}, m.id {dir} LIMIT ")).push_bind(limit + 1);
    let mut rows: Vec<SummaryRow> = qb.build_query_as().fetch_all(db).await?;
    let next_cursor = if rows.len() as i64 > limit {
        rows.truncate(limit as usize);
        rows.last().map(|r| format!("{}:{}", r.received_at, r.id))
    } else {
        None
    };
    let mut count = QueryBuilder::<Sqlite>::new("SELECT COUNT(*), COALESCE(SUM(m.is_read = 0), 0) FROM messages m");
    push_filters(&mut count, q);
    let (total, unread): (i64, i64) = count.build_query_as().fetch_one(db).await?;
    Ok(Page { items: rows.into_iter().map(Summary::from).collect(), total, unread, next_cursor })
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct Patch {
    pub is_read: Option<bool>,
    pub is_starred: Option<bool>,
    pub tags: Option<Vec<String>>,
}

pub async fn update(db: &Db, id: &str, patch: &Patch) -> ApiResult<()> {
    if let Some(tags) = &patch.tags {
        if tags.len() > 20 || tags.iter().any(|t| t.is_empty() || t.len() > 50) {
            return Err(ApiError::validation("up to 20 tags of 1-50 characters"));
        }
    }
    sqlx::query(
        "UPDATE messages SET is_read = COALESCE(?, is_read), is_starred = COALESCE(?, is_starred), tags = COALESCE(?, tags) WHERE id = ?",
    )
    .bind(patch.is_read)
    .bind(patch.is_starred)
    .bind(patch.tags.as_ref().map(serde_json::to_string).transpose()?)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn mark_all_read(db: &Db, project_id: &str, inbox_id: Option<&str>, folder: &str) -> ApiResult<u64> {
    Ok(sqlx::query(
        "UPDATE messages SET is_read = 1 WHERE project_id = ?1 AND (?2 IS NULL OR inbox_id = ?2) AND folder = ?3 AND is_read = 0",
    )
    .bind(project_id)
    .bind(inbox_id)
    .bind(folder)
    .execute(db)
    .await?
    .rows_affected())
}

pub async fn delete(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query("DELETE FROM messages WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}

/// Deletes the messages matching a query (or everything in the project/inbox when the filter is empty).
pub async fn delete_matching(db: &Db, q: &ListQuery) -> ApiResult<u64> {
    let mut qb = QueryBuilder::<Sqlite>::new("DELETE FROM messages WHERE id IN (SELECT m.id FROM messages m");
    push_filters(&mut qb, q);
    qb.push(")");
    Ok(qb.build().execute(db).await?.rows_affected())
}

/// Removes the oldest messages beyond `max` for a project.
pub async fn prune_to(db: &Db, project_id: &str, max: i64) -> ApiResult<u64> {
    Ok(sqlx::query(
        "DELETE FROM messages WHERE id IN (SELECT id FROM messages WHERE project_id = ? ORDER BY received_at DESC, id DESC LIMIT -1 OFFSET ?)",
    )
    .bind(project_id)
    .bind(max)
    .execute(db)
    .await?
    .rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::projects;

    async fn seed(db: &Db, subject: &str, to: &str) -> Summary {
        let project = projects::get(db, "default").await.unwrap();
        let inbox = crate::store::inboxes::default_for(db, &project.id).await.unwrap();
        let raw = format!("From: App <app@example.com>\r\nTo: {to}\r\nSubject: {subject}\r\n\r\nHello {subject}\r\n");
        let parsed = parse::index(raw.as_bytes());
        insert(
            db,
            Incoming {
                project_id: &project.id,
                inbox_id: &inbox.id,
                envelope_from: "app@example.com",
                envelope_to: &[to.to_string()],
                remote_addr: "127.0.0.1",
                smtp_username: None,
                raw: raw.as_bytes(),
                parsed: &parsed,
                placement: Placement::default(),
            },
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn insert_search_paginate_delete() {
        let db = crate::db::test_pool().await;
        projects::ensure_default(&db).await.unwrap();
        let a = seed(&db, "Welcome aboard", "alice@example.com").await;
        seed(&db, "Reset your password", "bob@example.com").await;
        seed(&db, "Invoice 42", "alice@example.com").await;
        let project_id = a.project_id.clone();

        let q = ListQuery { project_id: project_id.clone(), filter: Filter::parse("to:alice"), limit: 10, ..Default::default() };
        let page = list(&db, &q).await.unwrap();
        assert_eq!(page.total, 2);

        let q = ListQuery { project_id: project_id.clone(), filter: Filter::parse("passw"), limit: 10, ..Default::default() };
        assert_eq!(list(&db, &q).await.unwrap().items[0].subject, "Reset your password");

        let q = ListQuery { project_id: project_id.clone(), limit: 2, ..Default::default() };
        let first = list(&db, &q).await.unwrap();
        assert_eq!(first.items.len(), 2);
        let q2 = ListQuery { project_id: project_id.clone(), limit: 2, cursor: first.next_cursor.clone(), ..Default::default() };
        let second = list(&db, &q2).await.unwrap();
        assert_eq!(second.items.len(), 1);
        assert!(second.next_cursor.is_none());

        update(&db, &a.id, &Patch { is_read: Some(true), ..Default::default() }).await.unwrap();
        let q = ListQuery { project_id: project_id.clone(), filter: Filter::parse("is:unread"), limit: 10, ..Default::default() };
        assert_eq!(list(&db, &q).await.unwrap().total, 2);

        assert_eq!(prune_to(&db, &project_id, 1).await.unwrap(), 2);
        let q = ListQuery { project_id, filter: Filter::parse("welcome"), limit: 10, ..Default::default() };
        assert_eq!(delete_matching(&db, &q).await.unwrap(), 0);
    }
}
