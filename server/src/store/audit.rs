use serde::Serialize;
use sqlx::FromRow;

use crate::db::{new_id, now_ms, to_rfc3339, Db};
use crate::error::ApiResult;

#[derive(Debug, FromRow)]
struct Row {
    id: String,
    actor: String,
    action: String,
    target: String,
    project_id: Option<String>,
    ip: String,
    created_at: i64,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub id: String,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub project_id: Option<String>,
    pub ip: String,
    pub created_at: String,
}

/// Records a security-relevant action. Failures are logged, never propagated.
pub async fn record(db: &Db, actor: &str, action: &str, target: &str, project_id: Option<&str>, ip: &str) {
    let result = sqlx::query("INSERT INTO audit_log (id, actor, action, target, project_id, ip, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(new_id())
        .bind(actor)
        .bind(action)
        .bind(target)
        .bind(project_id)
        .bind(ip)
        .bind(now_ms())
        .execute(db)
        .await;
    if let Err(err) = result {
        tracing::warn!(error = %err, action, "failed to write audit log");
    }
}

pub async fn list(db: &Db, limit: i64, before: Option<i64>) -> ApiResult<Vec<Entry>> {
    let rows = sqlx::query_as::<_, Row>("SELECT * FROM audit_log WHERE (?1 IS NULL OR created_at < ?1) ORDER BY created_at DESC LIMIT ?2")
        .bind(before)
        .bind(limit.clamp(1, 500))
        .fetch_all(db)
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| Entry {
            id: r.id,
            actor: r.actor,
            action: r.action,
            target: r.target,
            project_id: r.project_id,
            ip: r.ip,
            created_at: to_rfc3339(r.created_at),
        })
        .collect())
}

/// Keeps the audit log bounded.
pub async fn prune(db: &Db, keep_days: i64) -> ApiResult<u64> {
    Ok(sqlx::query("DELETE FROM audit_log WHERE created_at < ?").bind(now_ms() - keep_days * 86_400_000).execute(db).await?.rows_affected())
}
