//! IMAP folders of an inbox and the per-message state an IMAP session works with.
//!
//! `INBOX` holds the captured mail. `Drafts` and `Sent` always exist; any other folder exists
//! once a client created it. Folder rows are created lazily, the first time a folder is used.

use serde::Serialize;
use sqlx::{AssertSqlSafe, FromRow};

use crate::db::{now_ms, Db};
use crate::error::{ApiError, ApiResult};
use crate::store::messages::{Flags, INBOX};

/// Folders every inbox has, with their special-use attribute (RFC 6154).
pub const DEFAULT_FOLDERS: [(&str, Option<&str>); 3] = [(INBOX, None), ("Drafts", Some("\\Drafts")), ("Sent", Some("\\Sent"))];

#[derive(Debug, Clone, FromRow)]
pub struct FolderRow {
    pub uid_validity: i64,
    pub uid_next: i64,
}

/// Folder with its message counts, as listed by the API.
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct FolderInfo {
    pub name: String,
    pub message_count: i64,
    pub unread_count: i64,
}

/// State of one message as seen by IMAP.
#[derive(Debug, Clone, FromRow)]
pub struct Meta {
    pub id: String,
    pub uid: i64,
    pub is_read: bool,
    pub is_starred: bool,
    pub is_answered: bool,
    pub is_draft: bool,
    pub is_deleted: bool,
    pub tags: String,
    pub size: i64,
    pub received_at: i64,
    pub sent_at: Option<i64>,
}

impl Meta {
    pub fn flags(&self) -> Flags {
        Flags { seen: self.is_read, flagged: self.is_starred, answered: self.is_answered, draft: self.is_draft, deleted: self.is_deleted }
    }
    pub fn keywords(&self) -> Vec<String> {
        serde_json::from_str(&self.tags).unwrap_or_default()
    }
}

const META_COLUMNS: &str = "id, uid, is_read, is_starred, is_answered, is_draft, is_deleted, tags, size, received_at, sent_at";

/// `INBOX` is case-insensitive; every other name is used as given.
pub fn canonical(name: &str) -> String {
    if name.eq_ignore_ascii_case(INBOX) {
        INBOX.to_string()
    } else {
        name.to_string()
    }
}

pub fn special_use(name: &str) -> Option<&'static str> {
    DEFAULT_FOLDERS.iter().find(|(n, _)| *n == name).and_then(|(_, attr)| *attr)
}

fn is_default(name: &str) -> bool {
    DEFAULT_FOLDERS.iter().any(|(n, _)| *n == name)
}

pub fn validate_name(name: &str) -> ApiResult<()> {
    if name.is_empty() || name.len() > 100 || name.trim() != name || name.chars().any(|c| c.is_control() || matches!(c, '*' | '%')) {
        return Err(ApiError::validation("folder names are 1-100 characters without wildcards or control characters"));
    }
    Ok(())
}

pub async fn get(db: &Db, inbox_id: &str, name: &str) -> ApiResult<Option<FolderRow>> {
    Ok(sqlx::query_as::<_, FolderRow>("SELECT uid_validity, uid_next FROM imap_folders WHERE inbox_id = ? AND name = ?")
        .bind(inbox_id)
        .bind(name)
        .fetch_optional(db)
        .await?)
}

pub async fn exists(db: &Db, inbox_id: &str, name: &str) -> ApiResult<bool> {
    Ok(is_default(name) || get(db, inbox_id, name).await?.is_some())
}

/// Returns the folder, creating its row when needed. The UIDVALIDITY of a new folder is its
/// creation time, so a folder deleted and created again never reuses the old value.
pub async fn ensure(db: &Db, inbox_id: &str, name: &str) -> ApiResult<FolderRow> {
    let now = now_ms();
    sqlx::query("INSERT OR IGNORE INTO imap_folders (inbox_id, name, uid_validity, uid_next, created_at) VALUES (?, ?, ?, 1, ?)")
        .bind(inbox_id)
        .bind(name)
        .bind(now / 1000)
        .bind(now)
        .execute(db)
        .await?;
    get(db, inbox_id, name).await?.ok_or_else(|| ApiError::not_found("folder"))
}

/// Names of the folders of an inbox: the default ones first, then the others by name.
pub async fn names(db: &Db, inbox_id: &str) -> ApiResult<Vec<String>> {
    let stored: Vec<String> =
        sqlx::query_scalar("SELECT name FROM imap_folders WHERE inbox_id = ? ORDER BY name").bind(inbox_id).fetch_all(db).await?;
    let mut names: Vec<String> = DEFAULT_FOLDERS.iter().map(|(n, _)| n.to_string()).collect();
    names.extend(stored.into_iter().filter(|n| !is_default(n)));
    Ok(names)
}

/// Folders that hold at least one message, for the API. `INBOX` is always listed.
pub async fn with_counts(db: &Db, project_id: &str, inbox_id: Option<&str>) -> ApiResult<Vec<FolderInfo>> {
    let mut rows = sqlx::query_as::<_, FolderInfo>(
        "SELECT folder AS name, COUNT(*) AS message_count, COALESCE(SUM(is_read = 0), 0) AS unread_count FROM messages \
         WHERE project_id = ?1 AND (?2 IS NULL OR inbox_id = ?2) GROUP BY folder ORDER BY folder = 'INBOX' DESC, folder",
    )
    .bind(project_id)
    .bind(inbox_id)
    .fetch_all(db)
    .await?;
    if rows.first().map(|f| f.name != INBOX).unwrap_or(true) {
        rows.insert(0, FolderInfo { name: INBOX.into(), message_count: 0, unread_count: 0 });
    }
    Ok(rows)
}

pub async fn create(db: &Db, inbox_id: &str, name: &str) -> ApiResult<()> {
    validate_name(name)?;
    if get(db, inbox_id, name).await?.is_some() {
        return Err(ApiError::conflict("folder.exists", "this folder already exists"));
    }
    ensure(db, inbox_id, name).await?;
    Ok(())
}

/// Deletes a folder and its messages; returns the number of messages removed.
pub async fn delete(db: &Db, inbox_id: &str, name: &str) -> ApiResult<u64> {
    let mut tx = db.begin().await?;
    let removed = sqlx::query("DELETE FROM messages WHERE inbox_id = ? AND folder = ?")
        .bind(inbox_id)
        .bind(name)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    sqlx::query("DELETE FROM imap_folders WHERE inbox_id = ? AND name = ?").bind(inbox_id).bind(name).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(removed)
}

pub async fn rename(db: &Db, inbox_id: &str, from: &str, to: &str) -> ApiResult<()> {
    validate_name(to)?;
    ensure(db, inbox_id, from).await?;
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE imap_folders SET name = ? WHERE inbox_id = ? AND name = ?")
        .bind(to)
        .bind(inbox_id)
        .bind(from)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE messages SET folder = ? WHERE inbox_id = ? AND folder = ?")
        .bind(to)
        .bind(inbox_id)
        .bind(from)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// `(messages, unseen)` of a folder.
pub async fn counts(db: &Db, inbox_id: &str, folder: &str) -> ApiResult<(i64, i64)> {
    Ok(sqlx::query_as("SELECT COUNT(*), COALESCE(SUM(is_read = 0), 0) FROM messages WHERE inbox_id = ? AND folder = ?")
        .bind(inbox_id)
        .bind(folder)
        .fetch_one(db)
        .await?)
}

/// UIDs of a folder in ascending order: position + 1 is the message sequence number.
pub async fn uids(db: &Db, inbox_id: &str, folder: &str) -> ApiResult<Vec<i64>> {
    Ok(sqlx::query_scalar("SELECT uid FROM messages WHERE inbox_id = ? AND folder = ? ORDER BY uid")
        .bind(inbox_id)
        .bind(folder)
        .fetch_all(db)
        .await?)
}

/// Messages of a folder whose UID is in `lo..=hi`, in ascending UID order.
pub async fn metas(db: &Db, inbox_id: &str, folder: &str, lo: i64, hi: i64) -> ApiResult<Vec<Meta>> {
    // Built only from the constant column list: no runtime value reaches the SQL text.
    Ok(sqlx::query_as::<_, Meta>(AssertSqlSafe(format!(
        "SELECT {META_COLUMNS} FROM messages WHERE inbox_id = ? AND folder = ? AND uid BETWEEN ? AND ? ORDER BY uid"
    )))
    .bind(inbox_id)
    .bind(folder)
    .bind(lo)
    .bind(hi)
    .fetch_all(db)
    .await?)
}

pub async fn set_flags(db: &Db, id: &str, flags: Flags, keywords: &[String]) -> ApiResult<()> {
    sqlx::query("UPDATE messages SET is_read = ?, is_starred = ?, is_answered = ?, is_draft = ?, is_deleted = ?, tags = ? WHERE id = ?")
        .bind(flags.seen)
        .bind(flags.flagged)
        .bind(flags.answered)
        .bind(flags.draft)
        .bind(flags.deleted)
        .bind(serde_json::to_string(keywords)?)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// First unseen UID of a folder, if any.
pub async fn first_unseen(db: &Db, inbox_id: &str, folder: &str) -> ApiResult<Option<i64>> {
    Ok(sqlx::query_scalar("SELECT MIN(uid) FROM messages WHERE inbox_id = ? AND folder = ? AND is_read = 0")
        .bind(inbox_id)
        .bind(folder)
        .fetch_one(db)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_validated() {
        assert!(validate_name("Archive 2026").is_ok());
        assert!(validate_name("").is_err());
        assert!(validate_name("a*b").is_err());
        assert!(validate_name(" padded").is_err());
        assert_eq!(canonical("inbox"), "INBOX");
        assert_eq!(canonical("Drafts"), "Drafts");
        assert_eq!(special_use("Sent"), Some("\\Sent"));
        assert_eq!(special_use("INBOX"), None);
    }
}
