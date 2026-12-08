//! What moderation reads of messages (slice 10.4): a person's last message
//! in a channel since a time (slow mode), and their recent messages (a ban
//! that deletes them). Both on `messages_by_author` (author, id): ids are
//! UUIDv7, so an id bound is a time bound.
//!
//! Slow mode is checked twice: cheaply before the send's transaction
//! ([`Messaging::last_post_since`]), and again in it under a lock on the
//! person in the channel ([`Messaging::last_post_locked_in`]), so two
//! sends at once can't both pass: the second waits for the first's commit
//! and then sees its message.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Error, Messaging};

/// The smallest UUIDv7 of `ms` (Unix milliseconds): every id minted at or
/// after it sorts at or after this one.
#[must_use]
pub fn id_floor(ms: i64) -> Uuid {
    let ms = u64::try_from(ms.max(0)).unwrap_or(0);
    let mut b = [0u8; 16];
    b[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
    b[6] = 0x70;
    b[8] = 0x80;
    Uuid::from_bytes(b)
}

/// The Unix milliseconds a UUIDv7 was minted at.
fn ms_of(id: Uuid) -> Option<i64> {
    let (s, n) = id.get_timestamp()?.to_unix();
    Some(i64::try_from(s).ok()? * 1000 + i64::from(n / 1_000_000))
}

impl Messaging {
    /// When `author` last wrote in `channel` at or after `since_ms` (Unix
    /// ms; deleted ones count: slow mode limits sending).
    ///
    /// # Errors
    /// The database failed.
    pub async fn last_post_since(
        &self,
        channel: Uuid,
        author: Uuid,
        since_ms: i64,
    ) -> Result<Option<i64>, Error> {
        let id = sqlx::query_scalar!(
            "SELECT id FROM messaging.messages
             WHERE author_id = $1 AND id >= $2 AND channel_id = $3 AND kind IN (0, 1)
             ORDER BY id DESC LIMIT 1",
            author,
            id_floor(since_ms),
            channel
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(id.and_then(ms_of))
    }

    /// [`Messaging::last_post_since`] in the send's transaction, after
    /// locking `author` in `channel` until it ends (a transaction-scoped
    /// advisory lock): a concurrent send by them there waits here until
    /// this one commits or rolls back, then sees its message.
    ///
    /// # Errors
    /// The database failed.
    pub async fn last_post_locked_in(
        conn: &mut PgConnection,
        channel: Uuid,
        author: Uuid,
        since_ms: i64,
    ) -> Result<Option<i64>, Error> {
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(
                 hashtextextended('messaging.slowmode:' || $1::text || $2::text, 0))",
            channel.to_string(),
            author.to_string()
        )
        .execute(&mut *conn)
        .await?;
        let id = sqlx::query_scalar!(
            "SELECT id FROM messaging.messages
             WHERE author_id = $1 AND id >= $2 AND channel_id = $3 AND kind IN (0, 1)
             ORDER BY id DESC LIMIT 1",
            author,
            id_floor(since_ms),
            channel
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(id.and_then(ms_of))
    }

    /// `author`'s messages (not deleted, newest first) since `since_ms`,
    /// at most `limit`: (channel, id).
    ///
    /// # Errors
    /// The database failed.
    pub async fn written_since(
        &self,
        author: Uuid,
        since_ms: i64,
        limit: i64,
    ) -> Result<Vec<(Uuid, Uuid)>, Error> {
        Ok(sqlx::query!(
            "SELECT channel_id, id FROM messaging.messages
             WHERE author_id = $1 AND id >= $2 AND kind IN (0, 1) AND deleted_at IS NULL
             ORDER BY id DESC LIMIT $3",
            author,
            id_floor(since_ms),
            limit
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| (r.channel_id, r.id))
        .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_floor_sorts_before_ids_of_its_time() {
        let now = 1_765_000_000_123_i64;
        let floor = id_floor(now);
        let later = Uuid::new_v7(uuid::Timestamp::from_unix(
            uuid::NoContext,
            1_765_000_000,
            123_000_000,
        ));
        assert!(id_floor(now - 1) < floor && floor <= later);
        assert_eq!(floor.get_version_num(), 7);
        assert_eq!(ms_of(later), Some(now));
    }
}
