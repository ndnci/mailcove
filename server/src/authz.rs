//! Authorization model.
//!
//! * Instance roles: `admin` (manages users and every project) and `member`.
//! * Project roles, ordered: `viewer` < `member` < `admin`.
//!   - viewer: read messages, compare, export.
//!   - member: + delete/mark/tag messages, share links, temporary inboxes, import.
//!   - admin: + project settings, members, inboxes and SMTP credentials, webhooks,
//!     simulation, project tokens.
//! * API tokens act either as their user (optionally restricted to one project and capped to a
//!   role) or as a project token (no user, fixed project and role).

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectRole {
    Viewer,
    Member,
    Admin,
}

impl ProjectRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Member => "member",
            Self::Admin => "admin",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "viewer" => Some(Self::Viewer),
            "member" => Some(Self::Member),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PrincipalKind {
    /// Authentication disabled (local mode): full access.
    Local,
    Session,
    UserToken,
    ProjectToken,
}

#[derive(Debug, Clone, Serialize)]
pub struct Principal {
    pub kind: PrincipalKind,
    pub user_id: Option<String>,
    pub email: String,
    pub name: String,
    pub instance_admin: bool,
    /// Project the credential is restricted to (API tokens).
    pub scope_project: Option<String>,
    /// Highest project role the credential may exercise (API tokens can be capped).
    pub role_cap: ProjectRole,
    #[serde(skip)]
    pub token_id: Option<String>,
}

impl Principal {
    pub fn local() -> Self {
        Self {
            kind: PrincipalKind::Local,
            user_id: None,
            email: "local@mailcove".into(),
            name: "Local".into(),
            instance_admin: true,
            scope_project: None,
            role_cap: ProjectRole::Admin,
            token_id: None,
        }
    }

    /// Label recorded in the audit log.
    pub fn actor(&self) -> String {
        match self.kind {
            PrincipalKind::ProjectToken => format!("token:{}", self.token_id.as_deref().unwrap_or("?")),
            _ => self.email.clone(),
        }
    }

    pub fn require_instance_admin(&self) -> ApiResult<()> {
        if self.instance_admin && self.scope_project.is_none() && self.role_cap == ProjectRole::Admin {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }

    pub fn require_user(&self) -> ApiResult<&str> {
        self.user_id.as_deref().ok_or_else(ApiError::forbidden)
    }

    /// Effective role on a project, if any.
    pub async fn project_role(&self, db: &Db, project_id: &str) -> ApiResult<Option<ProjectRole>> {
        if self.scope_project.as_deref().map(|p| p != project_id).unwrap_or(false) {
            return Ok(None);
        }
        let cap = self.role_cap;
        let base = if self.instance_admin {
            Some(ProjectRole::Admin)
        } else if let Some(user_id) = &self.user_id {
            let role: Option<String> = sqlx::query_scalar("SELECT role FROM project_members WHERE project_id = ? AND user_id = ?")
                .bind(project_id)
                .bind(user_id)
                .fetch_optional(db)
                .await?;
            role.as_deref().and_then(ProjectRole::parse)
        } else {
            // Project token: the scope is the grant.
            Some(cap)
        };
        Ok(base.map(|r| r.min(cap)))
    }

    /// Fails with 404 when the project is invisible and 403 when the role is too low.
    pub async fn require_project(&self, db: &Db, project_id: &str, needed: ProjectRole) -> ApiResult<ProjectRole> {
        match self.project_role(db, project_id).await? {
            None => Err(ApiError::not_found("project")),
            Some(role) if role >= needed => Ok(role),
            Some(_) => Err(ApiError::forbidden()),
        }
    }

    /// Projects visible to this principal.
    pub async fn visible_project_ids(&self, db: &Db) -> ApiResult<Vec<String>> {
        if let Some(project) = &self.scope_project {
            return Ok(vec![project.clone()]);
        }
        if self.instance_admin {
            return Ok(sqlx::query_scalar("SELECT id FROM projects ORDER BY created_at").fetch_all(db).await?);
        }
        let Some(user_id) = &self.user_id else { return Ok(vec![]) };
        Ok(sqlx::query_scalar("SELECT project_id FROM project_members WHERE user_id = ?").bind(user_id).fetch_all(db).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_are_ordered() {
        assert!(ProjectRole::Viewer < ProjectRole::Member);
        assert!(ProjectRole::Member < ProjectRole::Admin);
        assert_eq!(ProjectRole::Admin.min(ProjectRole::Viewer), ProjectRole::Viewer);
    }

    #[tokio::test]
    async fn scoped_token_cannot_see_other_projects() {
        let db = crate::db::test_pool().await;
        let mut p = Principal::local();
        p.scope_project = Some("p1".into());
        p.role_cap = ProjectRole::Viewer;
        assert_eq!(p.project_role(&db, "p2").await.unwrap(), None);
        assert_eq!(p.project_role(&db, "p1").await.unwrap(), Some(ProjectRole::Viewer));
        assert!(p.require_instance_admin().is_err());
    }
}
