//! A person's erasure (slice 14.2): their read positions, notification
//! settings, digests, do not disturb windows and notifications go.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Error, ReadStates};

impl ReadStates {
    /// In the caller's transaction: deletes everything read state keeps
    /// for `principal`. Safe to repeat.
    ///
    /// # Errors
    /// The database failed.
    pub async fn forget_person_in(conn: &mut PgConnection, principal: Uuid) -> Result<(), Error> {
        sqlx::query!(
            "DELETE FROM readstate.read_states WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "DELETE FROM readstate.notification_prefs WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "DELETE FROM readstate.digests WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "DELETE FROM readstate.dnd_summaries WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "DELETE FROM readstate.notifications WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }
}
