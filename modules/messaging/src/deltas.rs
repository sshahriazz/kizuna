//! Resync in one round trip (slice 2.4; ADR 035, docs/02 §9.2): a client
//! that missed changes sends every channel's cursor (the last seq it has)
//! at once, and gets back only the channels that moved on: each one's head,
//! and for the channels it has open, what happened since its cursor, from
//! the event log ([`crate::events`]), or "reload" when the log can't say
//! (the gap is older than the log's 7 days, or longer than a page).
//!
//! Three index reads in one read-only snapshot, whatever the number of
//! channels: the heads of the channels asked (`channel_heads` primary
//! key), then for the open ones that changed, the events after each cursor
//! (`channel_events` primary key, `LIMIT` per channel) joined to their
//! messages (`messages` primary key). Unchanged channels cost one head
//! row each and return nothing.

use uuid::Uuid;

use crate::events::EventKind;
use crate::{Error, Head, Messaging, Row, Stored};

/// Where a client is in one channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub channel: Uuid,
    /// The last seq it has (0: none).
    pub after: i64,
    /// It has the channel open (or recently): it wants what changed, not
    /// just the head.
    pub open: bool,
}

/// What changed in a channel since a cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Since {
    /// Every change after the cursor: the new messages in seq order, and
    /// older ones whose reactions changed (7.3), edited or deleted (7.1:
    /// a tombstone), each once, as they are now.
    Messages {
        created: Vec<Stored>,
        updated: Vec<Stored>,
    },
    /// The log doesn't reach back to the cursor, or more changed than one
    /// page holds: load the channel afresh (its newest page).
    Reload,
}

/// One channel that moved on past its cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delta {
    /// Its head now (as of the same snapshot as `since`).
    pub head: Head,
    /// What changed, for an open channel; `None` for one that isn't (the
    /// head is enough to show it unread).
    pub since: Option<Since>,
}

/// One event row as the deltas query reads it, its message if it has one.
struct EventRow {
    seq: i64,
    kind: i16,
    message: Option<Row>,
}

impl Messaging {
    /// The channels of `cursors` whose head is past their cursor, in the
    /// order asked; for the open ones, up to `per_channel` changes each
    /// (more is [`Since::Reload`]). Channels with no head yet (no message
    /// ever) and unchanged ones are left out.
    ///
    /// # Errors
    /// The database failed.
    pub async fn deltas(
        &self,
        cursors: &[Cursor],
        per_channel: usize,
    ) -> Result<Vec<Delta>, Error> {
        if cursors.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = cursors.iter().map(|c| c.channel).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let heads = sqlx::query!(
            r#"SELECT channel_id, workspace_id, last_seq, last_message_seq, last_message_id,
                      message_count
               FROM messaging.channel_heads WHERE channel_id = ANY($1)"#,
            &ids
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut heads: std::collections::HashMap<Uuid, Head> = heads
            .into_iter()
            .map(|r| {
                (
                    r.channel_id,
                    Head {
                        channel_id: r.channel_id,
                        workspace_id: r.workspace_id,
                        last_seq: r.last_seq,
                        last_message_seq: r.last_message_seq,
                        last_message_id: r.last_message_id,
                        message_count: r.message_count,
                    },
                )
            })
            .collect();
        let changed: Vec<Cursor> = cursors
            .iter()
            .filter(|c| heads.get(&c.channel).is_some_and(|h| h.last_seq > c.after))
            .copied()
            .collect();
        let open: Vec<&Cursor> = changed.iter().filter(|c| c.open).collect();
        let mut events: std::collections::HashMap<Uuid, Vec<EventRow>> =
            std::collections::HashMap::new();
        if !open.is_empty() {
            let channels: Vec<Uuid> = open.iter().map(|c| c.channel).collect();
            let afters: Vec<i64> = open.iter().map(|c| c.after).collect();
            // One more than a page: more than that is a reload.
            let take = i64::try_from(per_channel.saturating_add(1)).unwrap_or(i64::MAX);
            let rows = sqlx::query!(
                r#"SELECT c.id AS "channel_id!", e.seq AS "seq!", e.kind AS "kind!",
                          m.id AS "id?", m.seq AS "message_seq?",
                          m.author_id AS "author_id?", m.kind AS "message_kind?",
                          m.reply_to_id AS "reply_to_id?",
                          m.key_id AS "key_id?", m.body_ct AS "body_ct?",
                          m.body_nonce AS "body_nonce?", m.body_format AS "body_format?",
                          m.mention_user_ids AS "mention_user_ids?",
                          m.mention_role_ids AS "mention_role_ids?",
                          m.mention_everyone AS "mention_everyone?",
                          m.mention_here AS "mention_here?",
                          m.attachment_ids AS "attachment_ids?",
                          (extract(epoch FROM m.created_at) * 1000)::bigint AS "created_ms?",
                          (extract(epoch FROM m.edited_at) * 1000)::bigint AS "edited_ms?",
                          m.deleted_at IS NOT NULL AS "deleted?",
                          messaging.reaction_emojis(m.reaction_summary) AS "reaction_emojis?",
                          messaging.reaction_counts(m.reaction_summary) AS "reaction_counts?",
                          m.thread_id AS "thread_id?", m.flags AS "flags?"
                   FROM unnest($1::uuid[], $2::bigint[]) AS c(id, after)
                   CROSS JOIN LATERAL (
                     SELECT seq, kind, message_id FROM messaging.channel_events e
                     WHERE e.channel_id = c.id AND e.seq > c.after
                     ORDER BY e.seq
                     LIMIT $3
                   ) e
                   LEFT JOIN messaging.messages m ON m.channel_id = c.id AND m.id = e.message_id
                   ORDER BY c.id, e.seq"#,
                &channels,
                &afters,
                take
            )
            .fetch_all(&mut *tx)
            .await?;
            for r in rows {
                let message = match (
                    r.id,
                    r.message_seq,
                    r.author_id,
                    r.message_kind,
                    r.key_id,
                    r.body_ct,
                    r.body_nonce,
                    r.body_format,
                    r.created_ms,
                ) {
                    (
                        Some(id),
                        Some(seq),
                        Some(author_id),
                        Some(kind),
                        Some(key_id),
                        Some(body_ct),
                        Some(body_nonce),
                        Some(body_format),
                        Some(created_ms),
                    ) => Some(Row {
                        channel_id: r.channel_id,
                        id,
                        seq,
                        author_id,
                        kind,
                        reply_to_id: r.reply_to_id,
                        key_id,
                        body_ct,
                        body_nonce,
                        body_format,
                        mention_user_ids: r.mention_user_ids.unwrap_or_default(),
                        mention_role_ids: r.mention_role_ids.unwrap_or_default(),
                        mention_everyone: r.mention_everyone.unwrap_or_default(),
                        mention_here: r.mention_here.unwrap_or_default(),
                        attachment_ids: r.attachment_ids.unwrap_or_default(),
                        created_ms,
                        edited_ms: r.edited_ms,
                        deleted: r.deleted.unwrap_or_default(),
                        reaction_emojis: r.reaction_emojis.unwrap_or_default(),
                        reaction_counts: r.reaction_counts.unwrap_or_default(),
                        thread_id: r.thread_id,
                        flags: r.flags.unwrap_or_default(),
                    }),
                    _ => None,
                };
                events.entry(r.channel_id).or_default().push(EventRow {
                    seq: r.seq,
                    kind: r.kind,
                    message,
                });
            }
        }
        tx.commit().await?;
        Ok(changed
            .into_iter()
            .filter_map(|c| {
                let head = heads.remove(&c.channel)?;
                let since = c.open.then(|| {
                    since(
                        c.after,
                        head.last_seq,
                        events.remove(&c.channel),
                        per_channel,
                    )
                });
                Some(Delta { head, since })
            })
            .collect())
    }
}

/// What changed after `after`, from its events (seq order, at most
/// `per_channel + 1`), given the head's `last_seq`.
fn since(after: i64, last_seq: i64, events: Option<Vec<EventRow>>, per_channel: usize) -> Since {
    let events = events.unwrap_or_default();
    // The log must start right after the cursor (else its start was
    // dropped, or it predates the log), fit a page, and reach the head.
    let starts = events.first().is_some_and(|e| e.seq == after + 1);
    let reaches = events.last().is_some_and(|e| e.seq == last_seq);
    if !starts || !reaches || events.len() > per_channel {
        return Since::Reload;
    }
    let mut created = Vec::with_capacity(events.len());
    let mut updated: Vec<Stored> = Vec::new();
    for e in events {
        match (EventKind::from_db(e.kind), e.message) {
            (Some(EventKind::Created), Some(m)) => created.push(Stored::from(m)),
            // Its row as it is now; once per message, and not if it is
            // new here too (that row is as new).
            (
                Some(
                    EventKind::Reacted
                    | EventKind::Edited
                    | EventKind::Deleted
                    | EventKind::Threaded,
                ),
                Some(m),
            ) => {
                if !updated.iter().any(|u| u.id == m.id) {
                    updated.push(Stored::from(m));
                }
            }
            // Changed, since gone: nothing to show.
            (
                Some(
                    EventKind::Reacted
                    | EventKind::Edited
                    | EventKind::Deleted
                    | EventKind::Threaded,
                ),
                None,
            ) => {}
            // A kind this build doesn't know, or a created message that is
            // gone: the client can't apply it, so it loads afresh.
            _ => return Since::Reload,
        }
    }
    updated.retain(|u| !created.iter().any(|c| c.id == u.id));
    Since::Messages { created, updated }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn created(seq: i64) -> EventRow {
        let channel = Uuid::nil();
        EventRow {
            seq,
            kind: EventKind::Created.as_db(),
            message: Some(Row {
                channel_id: channel,
                id: Uuid::nil(),
                seq,
                author_id: Uuid::nil(),
                kind: 0,
                reply_to_id: None,
                key_id: Uuid::nil(),
                body_ct: Vec::new(),
                body_nonce: Vec::new(),
                body_format: 1,
                mention_user_ids: Vec::new(),
                mention_role_ids: Vec::new(),
                mention_everyone: false,
                mention_here: false,
                attachment_ids: Vec::new(),
                created_ms: 0,
                edited_ms: None,
                deleted: false,
                reaction_emojis: Vec::new(),
                reaction_counts: Vec::new(),
                thread_id: None,
                flags: 0,
            }),
        }
    }

    fn seqs(s: &Since) -> Option<Vec<i64>> {
        match s {
            Since::Messages { created, .. } => Some(created.iter().map(|m| m.seq).collect()),
            Since::Reload => None,
        }
    }

    #[test]
    fn a_dense_log_from_the_cursor_to_the_head_is_the_delta() {
        let s = since(4, 6, Some(vec![created(5), created(6)]), 10);
        assert_eq!(seqs(&s), Some(vec![5, 6]));
    }

    #[test]
    fn a_log_that_starts_late_or_stops_short_is_a_reload() {
        // The log starts after the cursor: its oldest rows were dropped.
        assert_eq!(since(4, 6, Some(vec![created(6)]), 10), Since::Reload);
        // Nothing in the log for a channel that moved on.
        assert_eq!(since(4, 6, None, 10), Since::Reload);
        // More than a page: the page limit cut it short of the head.
        assert_eq!(
            since(0, 3, Some(vec![created(1), created(2)]), 1),
            Since::Reload
        );
        assert_eq!(
            since(0, 2, Some(vec![created(1), created(2)]), 1),
            Since::Reload,
            "a page and one more"
        );
    }

    #[test]
    fn an_unknown_kind_or_a_missing_message_is_a_reload() {
        let mut unknown = created(5);
        unknown.kind = 42;
        assert_eq!(since(4, 5, Some(vec![unknown]), 10), Since::Reload);
        let mut gone = created(5);
        gone.message = None;
        assert_eq!(since(4, 5, Some(vec![gone]), 10), Since::Reload);
    }
}
