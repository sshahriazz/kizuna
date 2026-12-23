//! Saved items (slice 7.5; docs/03 §5.5): a person's own list of messages
//! ("Save for later"), each with an optional reminder and a done mark.
//!
//! The reminder itself is the app's durable job; here it is the row's
//! `remind_at`, and [`Messaging::remind`] sets `reminded_at` once, only
//! while the reminder is still the one the job was made for, so a stale or
//! repeated job does nothing.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Error, Messaging};

/// A saved message as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Saved {
    pub channel: Uuid,
    pub message: Uuid,
    pub remind_at_ms: Option<i64>,
    pub reminded_at_ms: Option<i64>,
    pub done_at_ms: Option<i64>,
    pub saved_at_ms: i64,
}

/// A save to make or change.
#[derive(Debug, Clone, Copy)]
pub struct SavedPut {
    pub principal: Uuid,
    pub channel: Uuid,
    pub message: Uuid,
    /// The reminder (none: no reminder); a new time sets it off again.
    pub remind_at_ms: Option<i64>,
    pub done: bool,
    /// The most a person keeps saved: a new one past it is refused.
    pub max: i64,
}

/// A saved row and whether its reminder changed with this put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedChange {
    pub saved: Saved,
    /// The reminder before (none: it had none, or it is new).
    pub reminder_was: Option<i64>,
}

impl Messaging {
    // `before` reads the row as the statement found it (no `FOR UPDATE`:
    // that would follow the upsert to the new row); the upsert locks it.

    /// Saves `p.message` for `p.principal`, or changes its reminder and
    /// done mark, in the caller's transaction (`conn`). The message must be
    /// in the channel (deleted ones are refused).
    ///
    /// # Errors
    /// [`Error::NoSuchMessage`], [`Error::TooManySaved`], or the database
    /// failed.
    pub async fn put_saved(conn: &mut PgConnection, p: &SavedPut) -> Result<SavedChange, Error> {
        sqlx::query_scalar!(
            "SELECT 1 AS one FROM messaging.messages
             WHERE channel_id = $1 AND id = $2 AND deleted_at IS NULL",
            p.channel,
            p.message
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NoSuchMessage)?;
        let row = sqlx::query!(
            r#"WITH before AS (
                 SELECT (extract(epoch FROM remind_at) * 1000)::bigint AS remind_ms
                 FROM messaging.saved_items
                 WHERE principal_id = $1 AND channel_id = $2 AND message_id = $3
               ), put AS (
                 INSERT INTO messaging.saved_items AS s
                   (principal_id, channel_id, message_id, remind_at, done_at)
                 VALUES ($1, $2, $3, 'epoch'::timestamptz + $4::bigint * interval '1 millisecond',
                         CASE WHEN $5 THEN now() END)
                 ON CONFLICT (principal_id, channel_id, message_id) DO UPDATE
                   SET remind_at = EXCLUDED.remind_at,
                       reminded_at = CASE
                         WHEN s.remind_at IS NOT DISTINCT FROM EXCLUDED.remind_at
                         THEN s.reminded_at END,
                       done_at = CASE WHEN $5 THEN COALESCE(s.done_at, now()) END
                 RETURNING remind_at, reminded_at, done_at, created_at
               )
               SELECT (extract(epoch FROM put.remind_at) * 1000)::bigint AS "remind_ms?",
                      (extract(epoch FROM put.reminded_at) * 1000)::bigint AS "reminded_ms?",
                      (extract(epoch FROM put.done_at) * 1000)::bigint AS "done_ms?",
                      (extract(epoch FROM put.created_at) * 1000)::bigint AS "saved_ms!",
                      EXISTS (SELECT 1 FROM before) AS "existed!",
                      (SELECT remind_ms FROM before) AS "remind_was?"
               FROM put"#,
            p.principal,
            p.channel,
            p.message,
            p.remind_at_ms,
            p.done
        )
        .fetch_one(&mut *conn)
        .await?;
        if !row.existed {
            let kept = sqlx::query_scalar!(
                r#"SELECT count(*) AS "n!" FROM messaging.saved_items WHERE principal_id = $1"#,
                p.principal
            )
            .fetch_one(&mut *conn)
            .await?;
            if kept > p.max {
                // The caller's transaction rolls back with the save.
                return Err(Error::TooManySaved);
            }
        }
        Ok(SavedChange {
            saved: Saved {
                channel: p.channel,
                message: p.message,
                remind_at_ms: row.remind_ms,
                reminded_at_ms: row.reminded_ms,
                done_at_ms: row.done_ms,
                saved_at_ms: row.saved_ms,
            },
            reminder_was: row.remind_was,
        })
    }

    /// Unsaves `message` for `principal`, in the caller's transaction; its
    /// reminder as it was if it was saved, `None` if it wasn't.
    ///
    /// # Errors
    /// The database failed.
    pub async fn unsave(
        conn: &mut PgConnection,
        principal: Uuid,
        (channel, message): (Uuid, Uuid),
    ) -> Result<Option<Option<i64>>, Error> {
        let row = sqlx::query!(
            r#"DELETE FROM messaging.saved_items
               WHERE principal_id = $1 AND channel_id = $2 AND message_id = $3
               RETURNING (extract(epoch FROM remind_at) * 1000)::bigint AS "remind_ms?""#,
            principal,
            channel,
            message
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| r.remind_ms))
    }

    /// Marks the reminder for `remind_at_ms` gone off, once: the saved row
    /// as it is now if it still has that reminder and it hadn't gone off,
    /// else `None` (unsaved, changed, or done before).
    ///
    /// # Errors
    /// The database failed.
    pub async fn remind(
        &self,
        principal: Uuid,
        (channel, message): (Uuid, Uuid),
        remind_at_ms: i64,
    ) -> Result<Option<Saved>, Error> {
        let row = sqlx::query!(
            r#"UPDATE messaging.saved_items
               SET reminded_at = now()
               WHERE principal_id = $1 AND channel_id = $2 AND message_id = $3
                 AND reminded_at IS NULL
                 AND (extract(epoch FROM remind_at) * 1000)::bigint = $4
               RETURNING (extract(epoch FROM remind_at) * 1000)::bigint AS "remind_ms?",
                         (extract(epoch FROM reminded_at) * 1000)::bigint AS "reminded_ms?",
                         (extract(epoch FROM done_at) * 1000)::bigint AS "done_ms?",
                         (extract(epoch FROM created_at) * 1000)::bigint AS "saved_ms!""#,
            principal,
            channel,
            message,
            remind_at_ms
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Saved {
            channel,
            message,
            remind_at_ms: r.remind_ms,
            reminded_at_ms: r.reminded_ms,
            done_at_ms: r.done_ms,
            saved_at_ms: r.saved_ms,
        }))
    }

    /// Which of `messages` (channel, message) `principal` saved, done ones
    /// too, in no particular order: what a page of history carries of the
    /// reader's (`History.saved`). One query on the primary key, one probe
    /// per message.
    ///
    /// # Errors
    /// The database failed.
    pub async fn saved_among(
        &self,
        principal: Uuid,
        messages: &[(Uuid, Uuid)],
    ) -> Result<Vec<Saved>, Error> {
        if messages.is_empty() {
            return Ok(Vec::new());
        }
        let (channels, ids): (Vec<Uuid>, Vec<Uuid>) = messages.iter().copied().unzip();
        let rows = sqlx::query!(
            r#"SELECT s.channel_id, s.message_id,
                      (extract(epoch FROM s.remind_at) * 1000)::bigint AS "remind_ms?",
                      (extract(epoch FROM s.reminded_at) * 1000)::bigint AS "reminded_ms?",
                      (extract(epoch FROM s.done_at) * 1000)::bigint AS "done_ms?",
                      (extract(epoch FROM s.created_at) * 1000)::bigint AS "saved_ms!"
               FROM unnest($2::uuid[], $3::uuid[]) AS m(channel_id, message_id)
               JOIN messaging.saved_items s
                 ON s.principal_id = $1 AND s.channel_id = m.channel_id
                AND s.message_id = m.message_id"#,
            principal,
            &channels,
            &ids
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Saved {
                channel: r.channel_id,
                message: r.message_id,
                remind_at_ms: r.remind_ms,
                reminded_at_ms: r.reminded_ms,
                done_at_ms: r.done_ms,
                saved_at_ms: r.saved_ms,
            })
            .collect())
    }

    /// Every saved item of `principal`'s in each of `channels`, done ones
    /// too, for the channels with at most `cap` (a channel with none: an
    /// empty list); those with more are left out. What a resync carries of
    /// the reader's (`ChannelDeltas.saved`). One query on the primary
    /// key's (principal, channel) prefix; at most the person's whole list
    /// (`SAVED_MAX`) is read.
    ///
    /// # Errors
    /// The database failed.
    pub async fn saved_in(
        &self,
        principal: Uuid,
        channels: &[Uuid],
        cap: usize,
    ) -> Result<Vec<(Uuid, Vec<Saved>)>, Error> {
        if channels.is_empty() {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(cap).unwrap_or(i64::MAX);
        let rows = sqlx::query!(
            r#"SELECT channel_id AS "channel_id!", message_id AS "message_id!",
                      n AS "n!", remind_ms, reminded_ms, done_ms, saved_ms AS "saved_ms!"
               FROM (
                 SELECT s.channel_id, s.message_id,
                        count(*) OVER (PARTITION BY s.channel_id) AS n,
                        row_number() OVER (PARTITION BY s.channel_id) AS rn,
                        (extract(epoch FROM s.remind_at) * 1000)::bigint AS remind_ms,
                        (extract(epoch FROM s.reminded_at) * 1000)::bigint AS reminded_ms,
                        (extract(epoch FROM s.done_at) * 1000)::bigint AS done_ms,
                        (extract(epoch FROM s.created_at) * 1000)::bigint AS saved_ms
                 FROM messaging.saved_items s
                 WHERE s.principal_id = $1 AND s.channel_id = ANY($2)
               ) x
               WHERE n <= $3 OR rn = 1"#,
            principal,
            channels,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        let mut out: Vec<(Uuid, Vec<Saved>)> = Vec::with_capacity(channels.len());
        for channel in channels {
            if !out.iter().any(|(c, _)| c == channel) {
                out.push((*channel, Vec::new()));
            }
        }
        let mut over = Vec::new();
        for r in rows {
            if r.n > limit {
                over.push(r.channel_id);
                continue;
            }
            if let Some((_, items)) = out.iter_mut().find(|(c, _)| *c == r.channel_id) {
                items.push(Saved {
                    channel: r.channel_id,
                    message: r.message_id,
                    remind_at_ms: r.remind_ms,
                    reminded_at_ms: r.reminded_ms,
                    done_at_ms: r.done_ms,
                    saved_at_ms: r.saved_ms,
                });
            }
        }
        out.retain(|(c, _)| !over.contains(c));
        Ok(out)
    }

    /// `principal`'s saved messages, done or open, newest first, older than
    /// `before` (`(saved_at_ms, message)`; none: from the newest), at most
    /// `limit`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn saved(
        &self,
        principal: Uuid,
        done: bool,
        before: Option<(i64, Uuid)>,
        limit: i64,
    ) -> Result<Vec<Saved>, Error> {
        let (before_ms, before_id) = before.map_or((None, Uuid::max()), |(ms, id)| (Some(ms), id));
        let rows = sqlx::query!(
            r#"SELECT channel_id, message_id,
                      (extract(epoch FROM remind_at) * 1000)::bigint AS "remind_ms?",
                      (extract(epoch FROM reminded_at) * 1000)::bigint AS "reminded_ms?",
                      (extract(epoch FROM done_at) * 1000)::bigint AS "done_ms?",
                      (extract(epoch FROM created_at) * 1000)::bigint AS "saved_ms!"
               FROM messaging.saved_items
               WHERE principal_id = $1 AND (done_at IS NOT NULL) = $2
                 AND ($3::bigint IS NULL OR (created_at, message_id) <
                      ('epoch'::timestamptz + $3 * interval '1 millisecond', $4))
               ORDER BY created_at DESC, message_id DESC
               LIMIT $5"#,
            principal,
            done,
            before_ms,
            before_id,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Saved {
                channel: r.channel_id,
                message: r.message_id,
                remind_at_ms: r.remind_ms,
                reminded_at_ms: r.reminded_ms,
                done_at_ms: r.done_ms,
                saved_at_ms: r.saved_ms,
            })
            .collect())
    }
}
