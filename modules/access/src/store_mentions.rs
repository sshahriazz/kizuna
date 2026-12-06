//! Which roles a message may mention (slice 7.4; docs/03 §5.3): read
//! here, decided by the app with the channel's `mention_everyone`.

use uuid::Uuid;

use super::Store;
use crate::Error;

/// A role of the workspace, as a mention sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MentionRole {
    pub id: Uuid,
    /// Anyone who may post may ping it: mentionable and not the base role
    /// (the base role is everyone: it needs `mention_everyone`, as
    /// `@channel` does).
    pub free: bool,
}

impl Store {
    /// Which of `roles` are roles of `workspace`, and whether each may be
    /// pinged by anyone who posts. One query on the primary key; the rest
    /// (another workspace's, deleted, unknown) are left out.
    ///
    /// # Errors
    /// The database failed.
    pub async fn mention_roles(
        &self,
        workspace: Uuid,
        roles: &[Uuid],
    ) -> Result<Vec<MentionRole>, Error> {
        if roles.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query!(
            r#"SELECT id, (mentionable AND NOT is_base) AS "free!"
               FROM access.roles
               WHERE id = ANY($1) AND workspace_id = $2"#,
            roles,
            workspace
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| MentionRole {
            id: r.id,
            free: r.free,
        })
        .collect())
    }
}
