//! Reactions (slice 7.3; docs/03 §5.5): who reacted with what, and the
//! counts on the message.
//!
//! A change is one transaction, in the caller's: the message row is locked
//! first (`FOR UPDATE`), so reactors on one message take turns and every
//! count is right; then the reaction row, the message's
//! `reaction_summary` (`{"👍": [count, first_ms]}`), and the channel's next
//! seq with its event (kind 2), so resync carries it. Reacting twice, or
//! removing what isn't there, changes nothing and takes no seq.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::events::EventKind;
use crate::{Error, Messaging};

/// A change that happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reacted {
    /// The channel's seq it took.
    pub seq: i64,
    /// How many have that emoji on the message now.
    pub count: u32,
    /// The channel's workspace (none: a DM).
    pub workspace: Option<Uuid>,
    /// Who wrote the message (whom the inbox tells, 13.1).
    pub author: Uuid,
    /// The message's own seq (1: a forum post's first, whose 👍 are its
    /// votes).
    pub message_seq: i64,
}

/// One reaction to add or remove.
#[derive(Debug, Clone, Copy)]
pub struct Reaction<'a> {
    pub channel: Uuid,
    pub message: Uuid,
    pub emoji: &'a str,
    pub principal: Uuid,
}

impl Messaging {
    /// Adds (`add`) or removes `r`, in the caller's transaction (`conn`);
    /// `None` when that changed nothing. A new emoji past `max_emojis` on
    /// the message is refused.
    ///
    /// # Errors
    /// [`Error::NoSuchMessage`], [`Error::TooManyReactions`], or the
    /// database failed.
    pub async fn react(
        conn: &mut PgConnection,
        r: Reaction<'_>,
        add: bool,
        max_emojis: usize,
    ) -> Result<Option<Reacted>, Error> {
        let at = sqlx::query!(
            r#"SELECT author_id, seq, reaction_summary ? $3 AS "has!",
                      (SELECT count(*) FROM jsonb_object_keys(reaction_summary)) AS "kinds!"
               FROM messaging.messages
               WHERE channel_id = $1 AND id = $2 AND deleted_at IS NULL
               FOR UPDATE"#,
            r.channel,
            r.message,
            r.emoji
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NoSuchMessage)?;
        let changed = if add {
            if !at.has && usize::try_from(at.kinds).unwrap_or(usize::MAX) >= max_emojis {
                return Err(Error::TooManyReactions);
            }
            sqlx::query_scalar!(
                "INSERT INTO messaging.reactions (channel_id, message_id, emoji, principal_id)
                 VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING RETURNING 1",
                r.channel,
                r.message,
                r.emoji,
                r.principal
            )
            .fetch_optional(&mut *conn)
            .await?
            .is_some()
        } else {
            sqlx::query_scalar!(
                "DELETE FROM messaging.reactions
                 WHERE channel_id = $1 AND message_id = $2 AND emoji = $3 AND principal_id = $4
                 RETURNING 1",
                r.channel,
                r.message,
                r.emoji,
                r.principal
            )
            .fetch_optional(&mut *conn)
            .await?
            .is_some()
        };
        if !changed {
            return Ok(None);
        }
        let count = sqlx::query_scalar!(
            r#"UPDATE messaging.messages
               SET reaction_summary = CASE
                 WHEN $4 THEN jsonb_set(reaction_summary, ARRAY[$3],
                   jsonb_build_array(
                     COALESCE((reaction_summary -> $3 ->> 0)::integer, 0) + 1,
                     COALESCE((reaction_summary -> $3 ->> 1)::bigint,
                              (extract(epoch FROM now()) * 1000)::bigint)))
                 WHEN (reaction_summary -> $3 ->> 0)::integer <= 1 THEN reaction_summary - $3
                 ELSE jsonb_set(reaction_summary, ARRAY[$3, '0'],
                   to_jsonb((reaction_summary -> $3 ->> 0)::integer - 1))
               END
               WHERE channel_id = $1 AND id = $2
               RETURNING COALESCE((reaction_summary -> $3 ->> 0)::integer, 0) AS "count!""#,
            r.channel,
            r.message,
            r.emoji,
            add
        )
        .fetch_one(&mut *conn)
        .await?;
        let head = sqlx::query!(
            r#"WITH head AS (
                 UPDATE messaging.channel_heads
                 SET last_seq = last_seq + 1, updated_at = now()
                 WHERE channel_id = $1
                 RETURNING workspace_id, last_seq
               ), logged AS (
                 INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
                 SELECT $1, head.last_seq, $3, $2 FROM head
               )
               SELECT workspace_id, last_seq AS "last_seq!" FROM head"#,
            r.channel,
            r.message,
            EventKind::Reacted.as_db()
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(Some(Reacted {
            seq: head.last_seq,
            count: u32::try_from(count).unwrap_or(0),
            workspace: head.workspace_id,
            author: at.author_id,
            message_seq: at.seq,
        }))
    }

    /// Which of `messages` (ids, of any channels) `principal` reacted to,
    /// and with what: `(message, emoji)` pairs. One read of the person's
    /// part of `reactions_by_principal`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn mine(
        &self,
        principal: Uuid,
        messages: &[Uuid],
    ) -> Result<Vec<(Uuid, String)>, Error> {
        if messages.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            "SELECT message_id, emoji FROM messaging.reactions
             WHERE principal_id = $1 AND message_id = ANY($2)",
            principal,
            messages
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.message_id, r.emoji)).collect())
    }

    /// Who reacted to `message` with `emoji`, in id order after `after`
    /// (none: from the start), at most `limit`. A range of the primary key.
    ///
    /// # Errors
    /// The database failed.
    pub async fn reactors(
        &self,
        (channel, message): (Uuid, Uuid),
        emoji: &str,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT principal_id FROM messaging.reactions
             WHERE channel_id = $1 AND message_id = $2 AND emoji = $3
               AND principal_id > $4
             ORDER BY principal_id
             LIMIT $5",
            channel,
            message,
            emoji,
            after.unwrap_or_else(Uuid::nil),
            limit
        )
        .fetch_all(&self.pool)
        .await?)
    }
}
