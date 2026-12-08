//! Scheduled messages (slice 7.5; docs/03 §5.5): a message written now and
//! sent later.
//!
//! The body is sealed by the app with the key the message will have, under
//! [`scheduled_aad`], and kept here until its time; the app's durable job
//! sends it. Sending is once: the job's transaction claims the row first
//! ([`Messaging::claim_scheduled`]: `scheduled` → `sent`, under the row's
//! lock) and writes the message in the same transaction, so a repeated or
//! concurrent run finds it sent, and a cancel or reschedule waits for the
//! send and then finds it gone.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Error, Messaging};

/// Names the column in [`scheduled_aad`].
const SCHEDULED_AAD_TAG: &[u8] = b"messaging.scheduled_messages.body_ct";
/// The length of [`scheduled_aad`]'s result: the tag (36 bytes) and four
/// UUIDs, 100 in all.
pub const SCHEDULED_AAD_LEN: usize = SCHEDULED_AAD_TAG.len() + 16 * 4;

/// The associated data a scheduled body is sealed with: the tag, the
/// scheduled message's id, its author, its channel and the key. A body
/// moved to another row, person, channel, column or key doesn't open.
#[must_use]
pub fn scheduled_aad(id: Uuid, author: Uuid, channel: Uuid, key: Uuid) -> [u8; SCHEDULED_AAD_LEN] {
    let mut aad = [0u8; SCHEDULED_AAD_LEN];
    let (tag, rest) = aad.split_at_mut(SCHEDULED_AAD_TAG.len());
    tag.copy_from_slice(SCHEDULED_AAD_TAG);
    rest[..16].copy_from_slice(id.as_bytes());
    rest[16..32].copy_from_slice(author.as_bytes());
    rest[32..48].copy_from_slice(channel.as_bytes());
    rest[48..].copy_from_slice(key.as_bytes());
    aad
}

/// Where a scheduled message is (`scheduled_messages.status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduledStatus {
    Scheduled,
    Sent,
    Cancelled,
    Failed,
}

impl ScheduledStatus {
    #[must_use]
    pub const fn as_db(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Sent => "sent",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    /// Unknown text (a newer node's) reads as failed: never sent again.
    #[must_use]
    pub fn from_db(s: &str) -> Self {
        match s {
            "scheduled" => Self::Scheduled,
            "sent" => Self::Sent,
            "cancelled" => Self::Cancelled,
            _ => Self::Failed,
        }
    }
}

/// A scheduled message as stored (the body still sealed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheduled {
    pub id: Uuid,
    pub author: Uuid,
    pub channel: Uuid,
    pub key_id: Uuid,
    pub body_ct: Vec<u8>,
    pub body_nonce: Vec<u8>,
    pub send_at_ms: i64,
    pub status: ScheduledStatus,
    pub job_id: Uuid,
    /// Sent: the message it became.
    pub message: Option<Uuid>,
    /// Failed: why, for the author.
    pub failure: Option<String>,
    pub created_at_ms: i64,
}

/// A scheduled message to keep, its body sealed.
#[derive(Debug, Clone, Copy)]
pub struct NewScheduled<'a> {
    pub id: Uuid,
    pub author: Uuid,
    pub channel: Uuid,
    pub key_id: Uuid,
    pub body_ct: &'a [u8],
    pub body_nonce: &'a [u8],
    pub send_at_ms: i64,
    /// The durable job that will send it.
    pub job_id: Uuid,
    /// The most an author may have waiting: a new one past it is refused.
    pub max: i64,
}

/// The columns every read returns, in [`Scheduled`]'s order.
macro_rules! scheduled_of {
    ($r:expr) => {
        Scheduled {
            id: $r.id,
            author: $r.author_id,
            channel: $r.channel_id,
            key_id: $r.key_id,
            body_ct: $r.body_ct,
            body_nonce: $r.body_nonce,
            send_at_ms: $r.send_ms,
            status: ScheduledStatus::from_db(&$r.status),
            job_id: $r.job_id,
            message: $r.message_id,
            failure: $r.failure,
            created_at_ms: $r.created_ms,
        }
    };
}

impl Messaging {
    /// Keeps `new` to be sent at its time, in the caller's transaction.
    ///
    /// # Errors
    /// [`Error::TooManyScheduled`], or the database failed.
    pub async fn schedule(
        conn: &mut PgConnection,
        new: &NewScheduled<'_>,
    ) -> Result<Scheduled, Error> {
        let r = sqlx::query!(
            r#"INSERT INTO messaging.scheduled_messages
                 (id, author_id, channel_id, key_id, body_ct, body_nonce, send_at, job_id)
               VALUES ($1, $2, $3, $4, $5, $6,
                       'epoch'::timestamptz + $7::bigint * interval '1 millisecond', $8)
               RETURNING id, author_id, channel_id, key_id, body_ct, body_nonce, status, job_id,
                         message_id, failure,
                         (extract(epoch FROM send_at) * 1000)::bigint AS "send_ms!",
                         (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!""#,
            new.id,
            new.author,
            new.channel,
            new.key_id,
            new.body_ct,
            new.body_nonce,
            new.send_at_ms,
            new.job_id
        )
        .fetch_one(&mut *conn)
        .await?;
        let waiting = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM messaging.scheduled_messages
               WHERE author_id = $1 AND status = 'scheduled'"#,
            new.author
        )
        .fetch_one(&mut *conn)
        .await?;
        if waiting > new.max {
            // The caller's transaction rolls back with it.
            return Err(Error::TooManyScheduled);
        }
        Ok(scheduled_of!(r))
    }

    /// Scheduled message `id`, whatever its status.
    ///
    /// # Errors
    /// The database failed.
    pub async fn scheduled(&self, id: Uuid) -> Result<Option<Scheduled>, Error> {
        let r = sqlx::query!(
            r#"SELECT id, author_id, channel_id, key_id, body_ct, body_nonce, status, job_id,
                      message_id, failure,
                      (extract(epoch FROM send_at) * 1000)::bigint AS "send_ms!",
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!"
               FROM messaging.scheduled_messages WHERE id = $1"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(r.map(|r| scheduled_of!(r)))
    }

    /// `author`'s messages waiting to be sent, soonest first, at most
    /// `limit`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn waiting(&self, author: Uuid, limit: i64) -> Result<Vec<Scheduled>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, author_id, channel_id, key_id, body_ct, body_nonce, status, job_id,
                      message_id, failure,
                      (extract(epoch FROM send_at) * 1000)::bigint AS "send_ms!",
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!"
               FROM messaging.scheduled_messages
               WHERE author_id = $1 AND status = 'scheduled'
               ORDER BY send_at, id
               LIMIT $2"#,
            author,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| scheduled_of!(r)).collect())
    }

    /// Every message `author` scheduled, whatever became of it, oldest
    /// first (their data export; a sent or cancelled one's body is empty).
    ///
    /// # Errors
    /// The database failed.
    pub async fn scheduled_by(&self, author: Uuid) -> Result<Vec<Scheduled>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, author_id, channel_id, key_id, body_ct, body_nonce, status, job_id,
                      message_id, failure,
                      (extract(epoch FROM send_at) * 1000)::bigint AS "send_ms!",
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!"
               FROM messaging.scheduled_messages
               WHERE author_id = $1
               ORDER BY created_at, id"#,
            author
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| scheduled_of!(r)).collect())
    }

    /// Messages still waiting whose time was before `before_ms`, soonest
    /// first, at most `limit` (the sweep's: their jobs should have sent
    /// them by now).
    ///
    /// # Errors
    /// The database failed.
    pub async fn overdue_scheduled(
        &self,
        before_ms: i64,
        limit: i64,
    ) -> Result<Vec<Scheduled>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, author_id, channel_id, key_id, body_ct, body_nonce, status, job_id,
                      message_id, failure,
                      (extract(epoch FROM send_at) * 1000)::bigint AS "send_ms!",
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!"
               FROM messaging.scheduled_messages
               WHERE status = 'scheduled'
                 AND send_at < 'epoch'::timestamptz + $1::bigint * interval '1 millisecond'
               ORDER BY send_at, id
               LIMIT $2"#,
            before_ms,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| scheduled_of!(r)).collect())
    }

    /// Moves `author`'s waiting message `id` to `send_at_ms`, in the
    /// caller's transaction; `None` if it isn't theirs or isn't waiting.
    ///
    /// # Errors
    /// The database failed.
    pub async fn reschedule(
        conn: &mut PgConnection,
        (id, author): (Uuid, Uuid),
        send_at_ms: i64,
    ) -> Result<Option<Scheduled>, Error> {
        let r = sqlx::query!(
            r#"UPDATE messaging.scheduled_messages
               SET send_at = 'epoch'::timestamptz + $3::bigint * interval '1 millisecond',
                   updated_at = now()
               WHERE id = $1 AND author_id = $2 AND status = 'scheduled'
               RETURNING id, author_id, channel_id, key_id, body_ct, body_nonce, status, job_id,
                         message_id, failure,
                         (extract(epoch FROM send_at) * 1000)::bigint AS "send_ms!",
                         (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!""#,
            id,
            author,
            send_at_ms
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(r.map(|r| scheduled_of!(r)))
    }

    /// Ends waiting message `id` as `status` (cancelled by `author`, or
    /// failed with `failure`: `author` none), in the caller's transaction;
    /// `None` if it isn't (theirs and) waiting.
    ///
    /// # Errors
    /// The database failed.
    pub async fn end_scheduled(
        conn: &mut PgConnection,
        (id, author): (Uuid, Option<Uuid>),
        status: ScheduledStatus,
        failure: Option<&str>,
    ) -> Result<Option<Scheduled>, Error> {
        let r = sqlx::query!(
            r#"UPDATE messaging.scheduled_messages
               SET status = $3, failure = $4, updated_at = now()
               WHERE id = $1 AND ($2::uuid IS NULL OR author_id = $2) AND status = 'scheduled'
               RETURNING id, author_id, channel_id, key_id, body_ct, body_nonce, status, job_id,
                         message_id, failure,
                         (extract(epoch FROM send_at) * 1000)::bigint AS "send_ms!",
                         (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!""#,
            id,
            author,
            status.as_db(),
            failure
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(r.map(|r| scheduled_of!(r)))
    }

    /// Claims waiting message `id` for sending as `message`, in the send's
    /// transaction: it is `sent` from here, and the row stays locked until
    /// the transaction ends (a rollback leaves it waiting). `false` if it
    /// isn't waiting (sent, cancelled or failed already).
    ///
    /// # Errors
    /// The database failed.
    pub async fn claim_scheduled(
        conn: &mut PgConnection,
        id: Uuid,
        message: Uuid,
    ) -> Result<bool, Error> {
        Ok(sqlx::query_scalar!(
            "UPDATE messaging.scheduled_messages
             SET status = 'sent', message_id = $2, body_ct = '\\x', updated_at = now()
             WHERE id = $1 AND status = 'scheduled'
             RETURNING 1",
            id,
            message
        )
        .fetch_optional(&mut *conn)
        .await?
        .is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_aad_is_column_id_author_channel_key() {
        let (i, a, c, k) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let aad = scheduled_aad(i, a, c, k);
        assert_eq!(aad.len(), 100);
        assert_eq!(&aad[..36], b"messaging.scheduled_messages.body_ct");
        assert_eq!(&aad[36..52], i.as_bytes());
        assert_eq!(&aad[52..68], a.as_bytes());
        assert_eq!(&aad[68..84], c.as_bytes());
        assert_eq!(&aad[84..], k.as_bytes());
        assert_ne!(scheduled_aad(a, i, c, k), aad, "order matters");
    }

    #[test]
    fn statuses_round_trip_and_unknown_ones_never_send() {
        for s in [
            ScheduledStatus::Scheduled,
            ScheduledStatus::Sent,
            ScheduledStatus::Cancelled,
            ScheduledStatus::Failed,
        ] {
            assert_eq!(ScheduledStatus::from_db(s.as_db()), s);
        }
        assert_eq!(ScheduledStatus::from_db("held"), ScheduledStatus::Failed);
    }
}
