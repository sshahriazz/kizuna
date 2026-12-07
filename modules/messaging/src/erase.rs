//! A person's erasure (slice 14.2): what messaging keeps for them alone
//! goes: their saved messages, drafts and scheduled messages (a scheduled
//! message's job then finds nothing to send). What they posted stays in
//! its place, unreadable once their keys are destroyed, as do their
//! reactions and pins, under "Deleted user" (docs/03 §11.4).

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Error, Messaging};

impl Messaging {
    /// In the caller's transaction: deletes `principal`'s saved messages,
    /// drafts and scheduled messages. Safe to repeat.
    ///
    /// # Errors
    /// The database failed.
    pub async fn forget_person_in(conn: &mut PgConnection, principal: Uuid) -> Result<(), Error> {
        sqlx::query!(
            "DELETE FROM messaging.saved_items WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "DELETE FROM messaging.draft_updates WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "DELETE FROM messaging.drafts WHERE principal_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "DELETE FROM messaging.scheduled_messages WHERE author_id = $1",
            principal
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }
}
