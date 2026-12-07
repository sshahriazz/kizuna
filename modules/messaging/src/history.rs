//! History pages (slice 6.2) and the messages replies quote (7.2).
//!
//! A page reads a channel in `seq` order on its primary key `(channel_id,
//! seq)`: the newest, before or after a seq, or around a seq or a message
//! id (`UNIQUE (channel_id, id)` gives its seq). At most two index range
//! scans of `limit + 1` rows and the head's row, whatever the channel's
//! length. [`Messaging::quoted`] reads messages by `(channel, id)`, on the
//! same unique index, so a page can carry the originals its replies quote.

use uuid::Uuid;

use crate::{Error, Messaging, PAGE_MAX, Row, Stored};

/// Where a page of history is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// The newest messages.
    Latest,
    /// Messages with a smaller seq.
    Before(i64),
    /// Messages with a larger seq.
    After(i64),
    /// That seq and the messages either side (half before, the rest from
    /// it on; a side that runs out gives its room to the other).
    Around(i64),
    /// That message and the messages either side.
    AroundId(Uuid),
}

/// A page of a channel's messages, oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub messages: Vec<Stored>,
    /// Older messages exist before the first.
    pub more_before: bool,
    /// Newer messages (up to `last_seq`) exist after the last.
    pub more_after: bool,
    /// The channel's newest seq when the page was read (0: none yet).
    /// Every message returned, and every flag, is as of it.
    pub last_seq: i64,
}

/// How many of each side an around page keeps: (before, from the anchor
/// on), given how many each side has (`have_*`, at most `n + 1`).
fn around_split(n: usize, have_before: usize, have_after: usize) -> (usize, usize) {
    let after = have_after.min((n - n / 2).max(n.saturating_sub(have_before)));
    let before = have_before.min(n - after);
    (before, after)
}

impl Messaging {
    /// A page of `channel`'s history at `anchor`, at most `limit` messages
    /// (clamped to 1..=[`PAGE_MAX`]), oldest first, bodies sealed. `None`:
    /// [`Anchor::AroundId`] names no message of the channel.
    ///
    /// Consistent without a transaction: the head is read first, and every
    /// message up to its `last_seq` committed with it (a message and its
    /// head bump commit together), so the page is bounded by it.
    ///
    /// # Errors
    /// The database failed.
    pub async fn page(
        &self,
        channel: Uuid,
        anchor: Anchor,
        limit: usize,
    ) -> Result<Option<Page>, Error> {
        let n = limit.clamp(1, PAGE_MAX);
        let last = self.head(channel).await?.map_or(0, |h| h.last_seq);
        let empty = Page {
            messages: Vec::new(),
            more_before: false,
            more_after: false,
            last_seq: last,
        };
        let at = match anchor {
            Anchor::AroundId(id) => {
                let found = sqlx::query_scalar!(
                    "SELECT seq FROM messaging.messages
                     WHERE channel_id = $1 AND id = $2 AND seq <= $3",
                    channel,
                    id,
                    last
                )
                .fetch_optional(&self.pool)
                .await?;
                match found {
                    Some(seq) => Anchor::Around(seq),
                    None => return Ok(None),
                }
            }
            other => other,
        };
        if last == 0 {
            return Ok(Some(empty));
        }
        let page = match at {
            // (An id was resolved to its seq above.)
            Anchor::Latest | Anchor::AroundId(_) => {
                let mut older = self.older(channel, last + 1, n + 1).await?;
                let more_before = older.len() > n;
                older.truncate(n);
                older.reverse();
                Page {
                    messages: older,
                    more_before,
                    more_after: false,
                    ..empty
                }
            }
            Anchor::Before(seq) => {
                let below = seq.clamp(1, last + 1);
                let mut older = self.older(channel, below, n + 1).await?;
                let more_before = older.len() > n;
                older.truncate(n);
                older.reverse();
                let more_after =
                    below <= last && !self.newer(channel, below - 1, last, 1).await?.is_empty();
                Page {
                    messages: older,
                    more_before,
                    more_after,
                    ..empty
                }
            }
            Anchor::After(seq) => {
                let above = seq.clamp(0, last);
                let mut newer = self.newer(channel, above, last, n + 1).await?;
                let more_after = newer.len() > n;
                newer.truncate(n);
                let more_before =
                    above >= 1 && !self.older(channel, above + 1, 1).await?.is_empty();
                Page {
                    messages: newer,
                    more_before,
                    more_after,
                    ..empty
                }
            }
            Anchor::Around(seq) => {
                let from = seq.clamp(1, last);
                let mut older = self.older(channel, from, n + 1).await?;
                let mut newer = self.newer(channel, from - 1, last, n + 1).await?;
                let (before, after) = around_split(n, older.len(), newer.len());
                let more_before = older.len() > before;
                let more_after = newer.len() > after;
                older.truncate(before);
                older.reverse();
                newer.truncate(after);
                older.append(&mut newer);
                Page {
                    messages: older,
                    more_before,
                    more_after,
                    ..empty
                }
            }
        };
        Ok(Some(page))
    }

    /// Up to `take` of `channel`'s messages with a seq below `below`,
    /// newest first (a backward range scan of the primary key).
    async fn older(&self, channel: Uuid, below: i64, take: usize) -> Result<Vec<Stored>, Error> {
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT channel_id, id, seq, author_id, kind, reply_to_id, key_id, body_ct,
                      body_nonce, body_format, mention_user_ids, mention_role_ids,
                      mention_everyone, mention_here, attachment_ids,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM edited_at) * 1000)::bigint AS "edited_ms?",
                      deleted_at IS NOT NULL AS "deleted!",
                      messaging.reaction_emojis(reaction_summary) AS "reaction_emojis!",
                      messaging.reaction_counts(reaction_summary) AS "reaction_counts!",
                      thread_id, flags
               FROM messaging.messages
               WHERE channel_id = $1 AND seq < $2
               ORDER BY seq DESC
               LIMIT $3"#,
            channel,
            below,
            i64::try_from(take).unwrap_or(i64::MAX)
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Stored::from).collect())
    }

    /// Up to `take` of `channel`'s messages with a seq above `above` and up
    /// to `upto`, oldest first.
    async fn newer(
        &self,
        channel: Uuid,
        above: i64,
        upto: i64,
        take: usize,
    ) -> Result<Vec<Stored>, Error> {
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT channel_id, id, seq, author_id, kind, reply_to_id, key_id, body_ct,
                      body_nonce, body_format, mention_user_ids, mention_role_ids,
                      mention_everyone, mention_here, attachment_ids,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM edited_at) * 1000)::bigint AS "edited_ms?",
                      deleted_at IS NOT NULL AS "deleted!",
                      messaging.reaction_emojis(reaction_summary) AS "reaction_emojis!",
                      messaging.reaction_counts(reaction_summary) AS "reaction_counts!",
                      thread_id, flags
               FROM messaging.messages
               WHERE channel_id = $1 AND seq > $2 AND seq <= $3
               ORDER BY seq
               LIMIT $4"#,
            channel,
            above,
            upto,
            i64::try_from(take).unwrap_or(i64::MAX)
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Stored::from).collect())
    }

    /// The messages named by `wanted` (`(channel, id)` pairs) that exist,
    /// sealed, in no particular order: the originals replies quote (7.2).
    /// One statement on `UNIQUE (channel_id, id)`, whatever the number.
    ///
    /// # Errors
    /// The database failed.
    pub async fn quoted(&self, wanted: &[(Uuid, Uuid)]) -> Result<Vec<Stored>, Error> {
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let (channels, ids): (Vec<Uuid>, Vec<Uuid>) = wanted.iter().copied().unzip();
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
               FROM unnest($1::uuid[], $2::uuid[]) AS w(channel_id, id)
               JOIN messaging.messages m ON m.channel_id = w.channel_id AND m.id = w.id"#,
            &channels,
            &ids
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Stored::from).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_around_page_is_split_and_a_short_side_gives_its_room_away() {
        // (n, have before, have from the anchor on) → (before, after)
        assert_eq!(around_split(10, 11, 11), (5, 5));
        assert_eq!(
            around_split(9, 10, 10),
            (4, 5),
            "the anchor's side gets the odd one"
        );
        assert_eq!(around_split(10, 2, 11), (2, 8));
        assert_eq!(around_split(10, 11, 1), (9, 1));
        assert_eq!(around_split(10, 3, 4), (3, 4));
        assert_eq!(around_split(1, 5, 5), (0, 1), "the anchor itself");
        assert_eq!(around_split(10, 0, 0), (0, 0));
    }
}
