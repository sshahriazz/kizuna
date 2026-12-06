//! The rail's order (slice 4.4): each person's own order of their
//! workspaces, kept on their memberships (`directory.members.rail_position`)
//! so it follows them to every device.
//!
//! - **Placed, then the rest:** the workspaces a person placed come first,
//!   as placed (positions 1, 2, … among theirs); the rest after them, oldest
//!   membership first. A workspace joined later (here or on another device)
//!   has no place yet, so it shows last until the rail is dragged again.
//! - **One transaction:** the person's memberships are locked in id order
//!   (two devices reordering at once wait for each other, never deadlock),
//!   only the positions that change are written, and the order is read back.
//!   Asking for the order it already has writes nothing.

use uuid::Uuid;

use crate::{Directory, Error};

impl Directory {
    /// Puts `principal`'s workspaces in `wanted`'s order: those named that
    /// they are an active member of, then the rest (oldest membership
    /// first). Returns their whole order now, and whether it changed.
    /// `wanted` holds no id twice (the caller checks).
    ///
    /// # Errors
    /// The database failed.
    pub async fn reorder(
        &self,
        principal: Uuid,
        wanted: &[Uuid],
    ) -> Result<(Vec<Uuid>, bool), Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            "SELECT workspace_id FROM directory.members
             WHERE principal_id = $1 AND status = 'active'
             ORDER BY workspace_id FOR UPDATE",
            principal
        )
        .fetch_all(&mut *tx)
        .await?;
        let changed = sqlx::query!(
            "WITH placed AS (
               SELECT m.workspace_id, row_number() OVER (ORDER BY t.ord)::int AS pos
               FROM unnest($2::uuid[]) WITH ORDINALITY AS t(id, ord)
               JOIN directory.members m
                 ON m.workspace_id = t.id AND m.principal_id = $1 AND m.status = 'active'
             ),
             mine AS (
               SELECT m.workspace_id, p.pos
               FROM directory.members m LEFT JOIN placed p USING (workspace_id)
               WHERE m.principal_id = $1 AND m.status = 'active'
             )
             UPDATE directory.members m SET rail_position = mine.pos, updated_at = now()
             FROM mine
             WHERE m.principal_id = $1 AND m.workspace_id = mine.workspace_id
               AND m.rail_position IS DISTINCT FROM mine.pos",
            principal,
            wanted
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let order = sqlx::query_scalar!(
            "SELECT m.workspace_id
             FROM directory.members m
             JOIN directory.workspaces w ON w.id = m.workspace_id
             WHERE m.principal_id = $1 AND m.status = 'active' AND w.deleted_at IS NULL
             ORDER BY m.rail_position NULLS LAST, m.joined_at, m.workspace_id",
            principal
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok((order, changed > 0))
    }
}
