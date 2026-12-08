//! The workspaces a person owns, as their account erasure sees them
//! (follow-up of 14.2; owner decision 2026-12-08): one others are in must
//! be handed over first; one they are alone in is deleted with them.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Directory, Error};

impl Directory {
    /// The workspaces `principal` owns (not deleted) that someone else is
    /// an active member of, by name: (id, name). One range of
    /// `workspaces_by_owner`, each probed in `members_active_by_ws`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn owned_with_others(&self, principal: Uuid) -> Result<Vec<(Uuid, String)>, Error> {
        let rows = sqlx::query!(
            "SELECT w.id, w.name FROM directory.workspaces w
             WHERE w.owner_id = $1 AND w.deleted_at IS NULL
               AND EXISTS (SELECT 1 FROM directory.members m
                           WHERE m.workspace_id = w.id AND m.status = 'active'
                             AND m.principal_id <> $1)
             ORDER BY w.name, w.id",
            principal
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.id, r.name)).collect())
    }

    /// In the caller's transaction: deletes the workspaces `principal`
    /// owns that nobody else is an active member of (`deleted_at`: every
    /// read of a workspace leaves it out from then on), and ends their
    /// membership there; the ids deleted now (none on a repeat).
    ///
    /// # Errors
    /// The database failed.
    pub async fn delete_owned_alone_in(
        conn: &mut PgConnection,
        principal: Uuid,
    ) -> Result<Vec<Uuid>, Error> {
        let gone = sqlx::query_scalar!(
            "UPDATE directory.workspaces w SET deleted_at = now()
             WHERE w.owner_id = $1 AND w.deleted_at IS NULL
               AND NOT EXISTS (SELECT 1 FROM directory.members m
                               WHERE m.workspace_id = w.id AND m.status = 'active'
                                 AND m.principal_id <> $1)
             RETURNING w.id",
            principal
        )
        .fetch_all(&mut *conn)
        .await?;
        if !gone.is_empty() {
            sqlx::query!(
                "UPDATE directory.members
                 SET status = 'left', rail_position = NULL, updated_at = now()
                 WHERE principal_id = $1 AND workspace_id = ANY($2) AND status = 'active'",
                principal,
                &gone
            )
            .execute(&mut *conn)
            .await?;
        }
        Ok(gone)
    }
}
