use serde::Serialize;
use sqlx::FromRow;

use crate::authz::ProjectRole;
use crate::db::{new_id, now_ms, to_rfc3339, Db};
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone, FromRow)]
pub struct ProjectRow {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub color: String,
    pub retention_hours: Option<i64>,
    pub max_messages: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Serialize)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub color: String,
    pub retention_hours: Option<i64>,
    pub max_messages: Option<i64>,
    pub created_at: String,
    pub role: Option<ProjectRole>,
    pub message_count: i64,
    pub unread_count: i64,
    pub inbox_count: i64,
}

pub const DEFAULT_SLUG: &str = "default";

pub async fn get(db: &Db, id_or_slug: &str) -> ApiResult<ProjectRow> {
    sqlx::query_as::<_, ProjectRow>("SELECT * FROM projects WHERE id = ?1 OR slug = ?1")
        .bind(id_or_slug)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("project"))
}

pub async fn to_dto(db: &Db, row: ProjectRow, role: Option<ProjectRole>) -> ApiResult<Project> {
    let (message_count, unread_count): (i64, i64) =
        sqlx::query_as("SELECT COUNT(*), COALESCE(SUM(is_read = 0), 0) FROM messages WHERE project_id = ? AND folder = 'INBOX'")
            .bind(&row.id)
            .fetch_one(db)
            .await?;
    let inbox_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM inboxes WHERE project_id = ?").bind(&row.id).fetch_one(db).await?;
    Ok(Project {
        id: row.id,
        slug: row.slug,
        name: row.name,
        description: row.description,
        color: row.color,
        retention_hours: row.retention_hours,
        max_messages: row.max_messages,
        created_at: to_rfc3339(row.created_at),
        role,
        message_count,
        unread_count,
        inbox_count,
    })
}

pub struct NewProject<'a> {
    pub slug: &'a str,
    pub name: &'a str,
    pub description: &'a str,
    pub color: &'a str,
    pub retention_hours: Option<i64>,
    pub max_messages: Option<i64>,
}

/// Creates a project with its default inbox.
pub async fn create(db: &Db, p: NewProject<'_>) -> ApiResult<ProjectRow> {
    let id = new_id();
    let now = now_ms();
    let mut tx = db.begin().await?;
    let exists: Option<String> = sqlx::query_scalar("SELECT id FROM projects WHERE slug = ?").bind(p.slug).fetch_optional(&mut *tx).await?;
    if exists.is_some() {
        return Err(ApiError::conflict("project.slug_taken", "a project with this slug already exists"));
    }
    sqlx::query("INSERT INTO projects (id, slug, name, description, color, retention_hours, max_messages, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(&id)
        .bind(p.slug)
        .bind(p.name)
        .bind(p.description)
        .bind(p.color)
        .bind(p.retention_hours)
        .bind(p.max_messages)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO inboxes (id, project_id, slug, name, kind, created_at) VALUES (?, ?, 'default', 'Default', 'default', ?)")
        .bind(new_id())
        .bind(&id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    get(db, &id).await
}

/// Makes sure the instance has at least the default project.
pub async fn ensure_default(db: &Db) -> anyhow::Result<()> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM projects").fetch_one(db).await?;
    if count == 0 {
        create(
            db,
            NewProject {
                slug: DEFAULT_SLUG,
                name: "Default",
                description: "",
                color: "#1565d8",
                retention_hours: None,
                max_messages: None,
            },
        )
        .await
        .map_err(|e| anyhow::anyhow!(e.message))?;
    }
    Ok(())
}

#[derive(Debug, Serialize, FromRow)]
pub struct Member {
    pub user_id: String,
    pub email: String,
    pub name: String,
    pub role: String,
}

pub async fn members(db: &Db, project_id: &str) -> ApiResult<Vec<Member>> {
    Ok(sqlx::query_as::<_, Member>(
        "SELECT u.id AS user_id, u.email, u.name, m.role FROM project_members m JOIN users u ON u.id = m.user_id WHERE m.project_id = ? ORDER BY u.email",
    )
    .bind(project_id)
    .fetch_all(db)
    .await?)
}

pub async fn set_member(db: &Db, project_id: &str, user_id: &str, role: ProjectRole) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO project_members (project_id, user_id, role, created_at) VALUES (?, ?, ?, ?) ON CONFLICT (project_id, user_id) DO UPDATE SET role = excluded.role",
    )
    .bind(project_id)
    .bind(user_id)
    .bind(role.as_str())
    .bind(now_ms())
    .execute(db)
    .await?;
    Ok(())
}

pub async fn remove_member(db: &Db, project_id: &str, user_id: &str) -> ApiResult<()> {
    let done =
        sqlx::query("DELETE FROM project_members WHERE project_id = ? AND user_id = ?").bind(project_id).bind(user_id).execute(db).await?;
    if done.rows_affected() == 0 {
        return Err(ApiError::not_found("member"));
    }
    Ok(())
}
