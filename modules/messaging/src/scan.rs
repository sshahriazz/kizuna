//! Walks for backfills (follow-up of 12.2; docs/03 §9.5): every message in
//! keyset pages (the search reindex), and the messages the event log says
//! changed in a time range (the search catch-up).
//!
//! - **Every message** ([`Messaging::scan`]): `(channel_id, seq)` after a
//!   cursor, on the primary key (a merge of the partitions' index scans),
//!   with each channel's `last_seq` read **in the same snapshot**: every
//!   change up to it is in the rows read and every later change gets a
//!   higher seq, so it is a version no newer change loses to.
//! - **What changed** ([`Messaging::touched`]): the event log's rows in
//!   `[from, upto)` by `(created_at, channel_id, seq)`, in windows of
//!   [`WINDOW_US`] so each page sorts one window's rows at most (the log
//!   has a block range index on `created_at`, no btree).

use uuid::Uuid;

use crate::{Error, Messaging, Row, Stored};

/// The event log is read a window of this many µs at a time (10 minutes).
pub const WINDOW_US: i64 = 600_000_000;

/// A place in the event log: after the change `(at_us, channel, seq)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogCursor {
    /// `created_at` in µs since the epoch.
    pub at_us: i64,
    pub channel: Uuid,
    pub seq: i64,
}

impl LogCursor {
    /// Just before everything at or after `at_us`.
    #[must_use]
    pub fn from_us(at_us: i64) -> Self {
        Self {
            at_us,
            channel: Uuid::nil(),
            seq: -1,
        }
    }
}

/// A message the event log says changed: `(channel, id)` and the seq of
/// its latest change seen.
pub type Touched = ((Uuid, Uuid), i64);

impl Messaging {
    /// Up to `limit` messages after `(channel, seq)` in `(channel_id, seq)`
    /// order (any kind, tombstones too), sealed, each with its channel's
    /// `last_seq` as of the same snapshot.
    ///
    /// # Errors
    /// The database failed.
    pub async fn scan(
        &self,
        (channel, seq): (Uuid, i64),
        limit: i64,
    ) -> Result<Vec<(Stored, i64)>, Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT m.channel_id AS "channel_id!", m.id AS "id!", m.seq AS "seq!",
                      m.author_id AS "author_id!", m.kind AS "kind!", m.reply_to_id,
                      m.key_id AS "key_id!", m.body_ct AS "body_ct!",
                      m.body_nonce AS "body_nonce!", m.body_format AS "body_format!",
                      m.mention_user_ids AS "mention_user_ids!",
                      m.mention_role_ids AS "mention_role_ids!",
                      m.mention_everyone AS "mention_everyone!",
                      m.mention_here AS "mention_here!",
                      m.attachment_ids AS "attachment_ids!",
                      (extract(epoch FROM m.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM m.edited_at) * 1000)::bigint AS "edited_ms?",
                      m.deleted_at IS NOT NULL AS "deleted!",
                      messaging.reaction_emojis(m.reaction_summary) AS "reaction_emojis!",
                      messaging.reaction_counts(m.reaction_summary) AS "reaction_counts!",
                      m.thread_id, m.flags AS "flags!"
               FROM messaging.messages m
               WHERE (m.channel_id, m.seq) > ($1, $2)
               ORDER BY m.channel_id, m.seq
               LIMIT $3"#,
            channel,
            seq,
            limit
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut channels: Vec<Uuid> = rows.iter().map(|r| r.channel_id).collect();
        channels.dedup();
        let heads: std::collections::HashMap<Uuid, i64> = sqlx::query!(
            "SELECT channel_id, last_seq FROM messaging.channel_heads
             WHERE channel_id = ANY($1)",
            &channels
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|h| (h.channel_id, h.last_seq))
        .collect();
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                // A message without a head can't be (its first message
                // makes it); its own seq is then the safe floor.
                let version = heads.get(&r.channel_id).copied().unwrap_or(r.seq);
                (Stored::from(r), version)
            })
            .collect())
    }

    /// The messages changed in the event log after `cursor` and before
    /// `upto_us`, from up to `limit` of its rows (one window at most):
    /// each message once with its latest seq seen, and where to read on
    /// from (`None`: `upto_us` reached).
    ///
    /// # Errors
    /// The database failed.
    pub async fn touched(
        &self,
        cursor: LogCursor,
        upto_us: i64,
        limit: i64,
    ) -> Result<(Vec<Touched>, Option<LogCursor>), Error> {
        let window_end = cursor.at_us.saturating_add(WINDOW_US).min(upto_us);
        if cursor.at_us >= upto_us {
            return Ok((Vec::new(), None));
        }
        let rows = sqlx::query!(
            r#"SELECT channel_id, seq, message_id,
                      (extract(epoch FROM created_at) * 1000000)::int8 AS "at_us!"
               FROM messaging.channel_events
               WHERE created_at >= timestamptz 'epoch' + $1::int8 * interval '1 microsecond'
                 AND created_at < timestamptz 'epoch' + $4::int8 * interval '1 microsecond'
                 AND (created_at, channel_id, seq)
                     > (timestamptz 'epoch' + $1::int8 * interval '1 microsecond', $2, $3)
               ORDER BY created_at, channel_id, seq
               LIMIT $5"#,
            cursor.at_us,
            cursor.channel,
            cursor.seq,
            window_end,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        let full = i64::try_from(rows.len()).unwrap_or(i64::MAX) >= limit;
        let next = match rows.last() {
            Some(last) if full => Some(LogCursor {
                at_us: last.at_us,
                channel: last.channel_id,
                seq: last.seq,
            }),
            _ if window_end >= upto_us => None,
            _ => Some(LogCursor::from_us(window_end)),
        };
        let mut touched: std::collections::HashMap<(Uuid, Uuid), i64> =
            std::collections::HashMap::new();
        for r in rows {
            if let Some(message) = r.message_id {
                let seen = touched.entry((r.channel_id, message)).or_insert(r.seq);
                *seen = (*seen).max(r.seq);
            }
        }
        let mut out: Vec<Touched> = touched.into_iter().collect();
        out.sort_unstable();
        Ok((out, next))
    }

    /// Whether any message is older than `before_ms` (a catch-up can't
    /// reach those: they need a reindex). A scan that stops at the first
    /// (the oldest rows come first); run once, by a first catch-up.
    ///
    /// # Errors
    /// The database failed.
    pub async fn any_before(&self, before_ms: i64) -> Result<bool, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM messaging.messages
                              WHERE created_at < to_timestamp($1::int8 / 1000.0)) AS "any!""#,
            before_ms
        )
        .fetch_one(&self.pool)
        .await?)
    }
}
