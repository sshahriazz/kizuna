//! What unread needs from messaging (slice 8.3; docs/03 §5.6, ADR 036),
//! each one statement for any number of channels:
//!
//! - [`Messaging::unread_heads`]: where each channel is (its newest
//!   message, and its newest `@channel` / role mention);
//! - [`Messaging::seqs_at`]: the last message before a time (someone's
//!   join), for "read up to when I joined";
//! - [`Messaging::broad_mentions`]: how many `@channel` / role mentions of
//!   a person are past where they read, counted on read on the partial
//!   index `messages_broad_mentions` (its predicate is repeated so the
//!   planner can use it).

use std::collections::HashMap;

use uuid::Uuid;

use crate::{Error, Messaging};

/// A channel's head as unread reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnreadHead {
    pub channel_id: Uuid,
    /// New messages only (unread compares against it).
    pub last_message_seq: i64,
    pub last_message_id: Option<Uuid>,
    /// The newest message mentioning `@channel` or a role (0: none).
    pub last_broad_mention_seq: i64,
}

/// The largest UUIDv7 of millisecond `ms`: every id minted at or before it
/// sorts at or below it.
fn last_id_at(ms: i64) -> Uuid {
    let ms = u64::try_from(ms.max(0)).unwrap_or(0) & 0xFFFF_FFFF_FFFF;
    let mut b = [0xFF_u8; 16];
    b[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
    Uuid::from_bytes(b)
}

impl Messaging {
    /// The heads of those of `channels` with a message, in no order.
    ///
    /// # Errors
    /// The database failed.
    pub async fn unread_heads(&self, channels: &[Uuid]) -> Result<Vec<UnreadHead>, Error> {
        if channels.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_as!(
            UnreadHead,
            "SELECT channel_id, last_message_seq, last_message_id, last_broad_mention_seq
             FROM messaging.channel_heads WHERE channel_id = ANY($1)",
            channels
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// For each `(channel, ms)`, the seq of the channel's last message
    /// written at or before `ms` (its id's time); channels with none are
    /// left out. One backward probe of `UNIQUE (channel_id, id)` each.
    ///
    /// # Errors
    /// The database failed.
    pub async fn seqs_at(&self, at: &[(Uuid, i64)]) -> Result<HashMap<Uuid, i64>, Error> {
        if at.is_empty() {
            return Ok(HashMap::new());
        }
        let (channels, bounds): (Vec<Uuid>, Vec<Uuid>) =
            at.iter().map(|&(c, ms)| (c, last_id_at(ms))).unzip();
        let rows = sqlx::query!(
            r#"SELECT c.id AS "channel_id!", s.seq AS "seq!"
               FROM unnest($1::uuid[], $2::uuid[]) AS c(id, bound)
               CROSS JOIN LATERAL (
                 SELECT seq FROM messaging.messages m
                 WHERE m.channel_id = c.id AND m.id <= c.bound
                 ORDER BY m.id DESC
                 LIMIT 1
               ) s"#,
            &channels,
            &bounds
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.channel_id, r.seq)).collect())
    }

    /// For each `(channel, after)`, how many messages past `after` mention
    /// `@channel` or one of `roles` (the reader's, the base role included),
    /// not written by `reader`. Channels with none are left out.
    ///
    /// # Errors
    /// The database failed.
    pub async fn broad_mentions(
        &self,
        after: &[(Uuid, i64)],
        roles: &[Uuid],
        reader: Uuid,
    ) -> Result<HashMap<Uuid, i64>, Error> {
        if after.is_empty() {
            return Ok(HashMap::new());
        }
        let (channels, seqs): (Vec<Uuid>, Vec<i64>) = after.iter().copied().unzip();
        let rows = sqlx::query!(
            r#"SELECT c.id AS "channel_id!", n.count AS "count!"
               FROM unnest($1::uuid[], $2::bigint[]) AS c(id, after)
               CROSS JOIN LATERAL (
                 SELECT count(*) AS count FROM messaging.messages m
                 WHERE m.channel_id = c.id AND m.seq > c.after
                   AND (m.mention_everyone OR cardinality(m.mention_role_ids) > 0)
                   AND (m.mention_everyone OR m.mention_role_ids && $3::uuid[])
                   AND m.author_id <> $4
               ) n
               WHERE n.count > 0"#,
            &channels,
            &seqs,
            roles,
            reader
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.channel_id, r.count)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_id_of_a_millisecond_sorts_after_every_id_minted_in_it() {
        let ms = 1_765_000_000_123_i64;
        let bound = last_id_at(ms);
        let ts = uuid::Timestamp::from_unix(uuid::NoContext, 1_765_000_000, 123_000_000);
        let inside = Uuid::new_v7(ts);
        assert!(inside <= bound);
        let after = Uuid::new_v7(uuid::Timestamp::from_unix(
            uuid::NoContext,
            1_765_000_000,
            124_000_000,
        ));
        assert!(after > bound);
        assert_eq!(last_id_at(-5), last_id_at(0));
    }
}
