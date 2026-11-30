//! SQLite connection pool and migrations.

use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

pub type Db = SqlitePool;

pub async fn connect(database: &str) -> anyhow::Result<Db> {
    let memory = database == ":memory:";
    let options = if memory {
        // A named shared-cache in-memory database lives as long as one connection is open;
        // the pool keeps a minimum connection alive.
        SqliteConnectOptions::from_str("sqlite:file:mailcove?mode=memory&cache=shared")?
    } else {
        if let Some(parent) = std::path::Path::new(database).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        SqliteConnectOptions::new()
            .filename(database)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
    }
    .foreign_keys(true)
    .busy_timeout(Duration::from_secs(10))
    .pragma("temp_store", "memory")
    .pragma("cache_size", "-8000");

    let pool = SqlitePoolOptions::new()
        .min_connections(1)
        .max_connections(if memory { 4 } else { 8 })
        .idle_timeout(if memory { None } else { Some(Duration::from_secs(300)) })
        .max_lifetime(if memory { None } else { Some(Duration::from_secs(3600)) })
        .connect_with(options)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

/// Current time in Unix milliseconds.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// New time-ordered identifier.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Converts stored milliseconds to an RFC 3339 timestamp for the API.
pub fn to_rfc3339(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn opt_rfc3339(ms: Option<i64>) -> Option<String> {
    ms.map(to_rfc3339)
}

#[cfg(test)]
pub async fn test_pool() -> Db {
    let options = SqliteConnectOptions::from_str("sqlite::memory:").unwrap().foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .min_connections(1)
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect_with(options)
        .await
        .unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    pool
}
