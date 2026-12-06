//! One-off backfills by workspace (`access.backfills`, written only by
//! `kizuna migrate`): a slice that changes what an older workspace should
//! have marks each workspace it has done, so the step runs once and what
//! people changed since is never put back. Slice 5.1's is
//! [`Store::backfill_channel_creation`]; others mark themselves here.

use sqlx::PgConnection;
use uuid::Uuid;

use super::Store;
use crate::Error;

impl Store {
    /// Marks backfill `name` done for `workspace` (in the caller's
    /// transaction, with the backfill's own writes); `false` when it was
    /// done before (the caller then does nothing).
    ///
    /// # Errors
    /// The database failed (as the app's role: it may only read).
    pub async fn first_backfill_in(
        conn: &mut PgConnection,
        name: &str,
        workspace: Uuid,
    ) -> Result<bool, Error> {
        let first = sqlx::query!(
            "INSERT INTO access.backfills (name, workspace_id) VALUES ($1, $2)
             ON CONFLICT (name, workspace_id) DO NOTHING",
            name,
            workspace
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(first > 0)
    }
}
