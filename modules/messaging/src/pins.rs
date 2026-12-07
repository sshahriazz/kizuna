//! Pins (slice 7.5; docs/03 §5.5): the messages kept at hand in a channel.
//!
//! A pin or unpin is one change of the channel, in the caller's
//! transaction, as a reaction is: the message row is locked first
//! (`FOR UPDATE`), then the `pins` row, the message's flag (bit1), and the
//! channel's next seq with the head's `pin_count` and an event (kind 6 or
//! 7), so resync carries the message with its flag. Pinning what is
//! pinned, or unpinning what isn't, changes nothing and takes no seq. A
//! deleted message is unpinned by its delete ([`crate::edits`]).

use sqlx::PgConnection;
use uuid::Uuid;

use crate::events::EventKind;
use crate::{Error, Messaging, Stored};

/// A pin or unpin that happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinChange {
    /// The channel's seq it took.
    pub seq: i64,
    /// The channel's pins now.
    pub pin_count: i32,
    /// The channel's workspace (none: a DM).
    pub workspace: Option<Uuid>,
}

/// One pin as the pins panel lists it: the message (sealed), who pinned
/// it and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPin {
    pub message: Stored,
    pub pinned_by: Uuid,
    pub pinned_at_ms: i64,
}

impl Messaging {
    /// Pins (`pin`) or unpins message `id` of `channel` as `principal`, in
    /// the caller's transaction (`conn`); `None` when that changed nothing.
    /// A new pin in a channel with `max` pins is refused.
    ///
    /// # Errors
    /// [`Error::NoSuchMessage`] (none, or deleted), [`Error::TooManyPins`],
    /// or the database failed.
    pub async fn pin(
        conn: &mut PgConnection,
        (channel, id): (Uuid, Uuid),
        principal: Uuid,
        pin: bool,
        max: i32,
    ) -> Result<Option<PinChange>, Error> {
        sqlx::query_scalar!(
            "SELECT 1 AS one FROM messaging.messages
             WHERE channel_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR UPDATE",
            channel,
            id
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NoSuchMessage)?;
        let changed = if pin {
            sqlx::query_scalar!(
                "INSERT INTO messaging.pins (channel_id, message_id, pinned_by)
                 VALUES ($1, $2, $3) ON CONFLICT DO NOTHING RETURNING 1",
                channel,
                id,
                principal
            )
            .fetch_optional(&mut *conn)
            .await?
            .is_some()
        } else {
            sqlx::query_scalar!(
                "DELETE FROM messaging.pins WHERE channel_id = $1 AND message_id = $2 RETURNING 1",
                channel,
                id
            )
            .fetch_optional(&mut *conn)
            .await?
            .is_some()
        };
        if !changed {
            return Ok(None);
        }
        let (step, kind) = if pin {
            (1, EventKind::Pinned)
        } else {
            (-1, EventKind::Unpinned)
        };
        let head = sqlx::query!(
            r#"WITH flagged AS (
                 UPDATE messaging.messages
                 SET flags = CASE WHEN $3::integer > 0 THEN flags | 2 ELSE flags & ~2 END
                 WHERE channel_id = $1 AND id = $2
               ), head AS (
                 UPDATE messaging.channel_heads
                 SET last_seq = last_seq + 1, pin_count = pin_count + $3::integer, updated_at = now()
                 WHERE channel_id = $1
                 RETURNING workspace_id, last_seq, pin_count
               ), logged AS (
                 INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
                 SELECT $1, head.last_seq, $4, $2 FROM head
               )
               SELECT workspace_id, last_seq AS "last_seq!", pin_count AS "pin_count!"
               FROM head"#,
            channel,
            id,
            step,
            kind.as_db()
        )
        .fetch_one(&mut *conn)
        .await?;
        if pin && head.pin_count > max {
            // The caller's transaction rolls back with the pin.
            return Err(Error::TooManyPins);
        }
        Ok(Some(PinChange {
            seq: head.last_seq,
            pin_count: head.pin_count,
            workspace: head.workspace_id,
        }))
    }

    /// `channel`'s pins, newest pin first, at most `limit`, each with its
    /// message as it is now (sealed).
    ///
    /// # Errors
    /// The database failed.
    pub async fn pins(&self, channel: Uuid, limit: i64) -> Result<Vec<StoredPin>, Error> {
        let rows = sqlx::query!(
            r#"SELECT message_id, pinned_by,
                      (extract(epoch FROM pinned_at) * 1000)::bigint AS "pinned_ms!"
               FROM messaging.pins WHERE channel_id = $1
               ORDER BY pinned_at DESC, message_id DESC
               LIMIT $2"#,
            channel,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        let wanted: Vec<(Uuid, Uuid)> = rows.iter().map(|r| (channel, r.message_id)).collect();
        let mut messages: std::collections::HashMap<Uuid, Stored> = self
            .quoted(&wanted)
            .await?
            .into_iter()
            .map(|m| (m.id, m))
            .collect();
        Ok(rows
            .into_iter()
            .filter_map(|r| {
                Some(StoredPin {
                    message: messages.remove(&r.message_id)?,
                    pinned_by: r.pinned_by,
                    pinned_at_ms: r.pinned_ms,
                })
            })
            .collect())
    }
}
