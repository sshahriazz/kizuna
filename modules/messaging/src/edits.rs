//! Edit and delete (slice 7.1; docs/03 §5.5): a message's words replaced
//! with its history kept, or the message emptied to a tombstone.
//!
//! - **Edit** ([`Messaging::edit`], in the caller's transaction): the
//!   message row is locked first, so edits of one message take turns and
//!   their revisions are numbered 1, 2, … with no gaps; then one statement
//!   (PG18 `RETURNING old`) moves the previous body, still sealed with its
//!   own key, into `message_revisions`, writes the new body and mentions
//!   on the message, and takes the channel's next seq with its event (kind
//!   3). `last_message_seq` doesn't move: an edit never makes a channel
//!   unread. Only its author edits a person's message; a system message
//!   or a deleted one isn't edited.
//! - **Delete** ([`Messaging::delete`]): one statement empties the message
//!   (body, mentions, files, reactions), removes its revisions and
//!   reactions (old words never outlive the delete), counts it out of the
//!   head's `message_count` and takes the next seq with its event (kind
//!   4). The row stays as a tombstone in its place, so replies still
//!   resolve their quote. Deleting again changes nothing and takes no
//!   seq. Who may delete is the app's to decide.
//! - **Revisions** ([`Messaging::revisions`]): the previous bodies, newest
//!   first, sealed; a range of the primary key.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::events::EventKind;
use crate::{Error, Kind, Mentions, Messaging};

/// An edit to write, its new body already sealed (with the AAD of the
/// message: [`crate::body_aad`], its author and kind unchanged).
#[derive(Debug, Clone, Copy)]
pub struct Edit<'a> {
    pub channel: Uuid,
    pub message: Uuid,
    /// Who edits: must be the message's author.
    pub editor: Uuid,
    /// Whom the new words mention, as the app checked them.
    pub mentions: &'a Mentions,
    pub key_id: Uuid,
    pub body_ct: &'a [u8],
    pub body_nonce: &'a [u8],
}

/// An edit written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edited {
    /// The channel's seq it took.
    pub seq: i64,
    /// The channel's workspace (none: a DM).
    pub workspace: Option<Uuid>,
    /// The number the replaced body got (1: the words as first sent).
    pub revision: i32,
    /// When (the transaction's time).
    pub edited_at_ms: i64,
}

/// A delete written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deleted {
    /// The channel's seq it took.
    pub seq: i64,
    /// The message's own seq (its place).
    pub message_seq: i64,
    pub workspace: Option<Uuid>,
    pub author: Uuid,
    /// The channel's live messages after it (a forum post's replies).
    pub message_count: i32,
    /// The files it had (media's attachments), to delete with it.
    pub attachments: Vec<Uuid>,
}

/// A replaced body, sealed as it was stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    /// 1: the words as first sent; each edit adds the next.
    pub revision: i32,
    pub editor: Uuid,
    pub key_id: Uuid,
    pub body_ct: Vec<u8>,
    pub body_nonce: Vec<u8>,
    /// When these words were replaced.
    pub replaced_at_ms: i64,
}

impl Messaging {
    /// Writes `e` in the caller's transaction (`conn`).
    ///
    /// # Errors
    /// [`Error::NoSuchMessage`] for no such message in the channel, or one
    /// deleted; [`Error::NotTheAuthor`] for someone else's message or a
    /// system message; the database failed.
    pub async fn edit(conn: &mut PgConnection, e: &Edit<'_>) -> Result<Edited, Error> {
        // Locked first, in its own statement: the next statement's
        // snapshot then sees every revision committed before it.
        let at = sqlx::query!(
            r#"SELECT author_id, kind, deleted_at IS NOT NULL AS "deleted!"
               FROM messaging.messages
               WHERE channel_id = $1 AND id = $2
               FOR UPDATE"#,
            e.channel,
            e.message
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NoSuchMessage)?;
        if at.deleted {
            return Err(Error::NoSuchMessage);
        }
        if at.author_id != e.editor || !Kind::from_db(at.kind).has_body() {
            return Err(Error::NotTheAuthor);
        }
        let m = e.mentions;
        let row = sqlx::query!(
            r#"WITH prev AS (
                 UPDATE messaging.messages m
                 SET key_id = $3, body_ct = $4, body_nonce = $5,
                     edited_at = now(), flags = m.flags | 1,
                     mention_user_ids = $6, mention_role_ids = $7,
                     mention_everyone = $8, mention_here = $9
                 WHERE m.channel_id = $1 AND m.id = $2
                 RETURNING old.key_id AS old_key, old.body_ct AS old_ct,
                           old.body_nonce AS old_nonce, m.seq, m.edited_at
               ), rev AS (
                 INSERT INTO messaging.message_revisions
                   (channel_id, message_id, revision, editor_id, key_id, body_ct, body_nonce)
                 SELECT $1, $2,
                        COALESCE((SELECT max(revision) FROM messaging.message_revisions
                                  WHERE channel_id = $1 AND message_id = $2), 0) + 1,
                        $10, prev.old_key, prev.old_ct, prev.old_nonce
                 FROM prev
                 RETURNING revision
               ), head AS (
                 UPDATE messaging.channel_heads h
                 SET last_seq = h.last_seq + 1,
                     last_broad_mention_seq =
                       CASE WHEN $8 OR cardinality($7::uuid[]) > 0
                            THEN GREATEST(h.last_broad_mention_seq, (SELECT seq FROM prev))
                            ELSE h.last_broad_mention_seq END,
                     updated_at = now()
                 WHERE h.channel_id = $1 AND EXISTS (SELECT 1 FROM prev)
                 RETURNING h.workspace_id, h.last_seq
               ), logged AS (
                 INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
                 SELECT $1, head.last_seq, $11, $2 FROM head
               )
               SELECT head.workspace_id, head.last_seq AS "seq!", rev.revision AS "revision!",
                      (extract(epoch FROM prev.edited_at) * 1000)::bigint AS "edited_ms!"
               FROM head, rev, prev"#,
            e.channel,
            e.message,
            e.key_id,
            e.body_ct,
            e.body_nonce,
            &m.users,
            &m.roles,
            m.everyone,
            m.here,
            e.editor,
            EventKind::Edited.as_db()
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(Edited {
            seq: row.seq,
            workspace: row.workspace_id,
            revision: row.revision,
            edited_at_ms: row.edited_ms,
        })
    }

    /// Deletes message `id` of `channel` in the caller's transaction
    /// (`conn`); `None` when there is no such message or it is already
    /// deleted (nothing written).
    ///
    /// # Errors
    /// The database failed.
    pub async fn delete(
        conn: &mut PgConnection,
        (channel, id): (Uuid, Uuid),
    ) -> Result<Option<Deleted>, Error> {
        let row = sqlx::query!(
            r#"WITH gone AS (
                 UPDATE messaging.messages m
                 SET deleted_at = now(), body_ct = '\x',
                     mention_user_ids = '{}', mention_role_ids = '{}',
                     mention_everyone = false, mention_here = false,
                     attachment_ids = '{}', reaction_summary = '{}'::jsonb,
                     flags = m.flags & ~34
                 WHERE m.channel_id = $1 AND m.id = $2 AND m.deleted_at IS NULL
                 RETURNING m.seq, m.author_id, old.attachment_ids
               ), revisions AS (
                 DELETE FROM messaging.message_revisions
                 WHERE channel_id = $1 AND message_id = $2 AND EXISTS (SELECT 1 FROM gone)
               ), reactions AS (
                 DELETE FROM messaging.reactions
                 WHERE channel_id = $1 AND message_id = $2 AND EXISTS (SELECT 1 FROM gone)
               ), cards AS (
                 DELETE FROM messaging.link_cards
                 WHERE message_id = $2 AND EXISTS (SELECT 1 FROM gone)
               ), unpinned AS (
                 DELETE FROM messaging.pins
                 WHERE channel_id = $1 AND message_id = $2 AND EXISTS (SELECT 1 FROM gone)
                 RETURNING 1
               ), head AS (
                 UPDATE messaging.channel_heads h
                 SET last_seq = h.last_seq + 1,
                     message_count = GREATEST(h.message_count - 1, 0),
                     pin_count = h.pin_count - (SELECT count(*) FROM unpinned)::integer,
                     updated_at = now()
                 WHERE h.channel_id = $1 AND EXISTS (SELECT 1 FROM gone)
                 RETURNING h.workspace_id, h.last_seq, h.message_count
               ), logged AS (
                 INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
                 SELECT $1, head.last_seq, $3, $2 FROM head
               )
               SELECT head.workspace_id, head.last_seq AS "seq!", gone.seq AS "message_seq!",
                      head.message_count AS "message_count!",
                      gone.author_id AS "author_id!", gone.attachment_ids AS "attachment_ids!"
               FROM head, gone"#,
            channel,
            id,
            EventKind::Deleted.as_db()
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| Deleted {
            seq: r.seq,
            message_seq: r.message_seq,
            workspace: r.workspace_id,
            author: r.author_id,
            message_count: r.message_count,
            attachments: r.attachment_ids,
        }))
    }

    /// Message `id`'s replaced bodies, newest first, below revision
    /// `before` (none: from the newest), at most `limit`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn revisions(
        &self,
        (channel, id): (Uuid, Uuid),
        before: Option<i32>,
        limit: i64,
    ) -> Result<Vec<Revision>, Error> {
        let rows = sqlx::query!(
            r#"SELECT revision, editor_id, key_id, body_ct, body_nonce,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "replaced_ms!"
               FROM messaging.message_revisions
               WHERE channel_id = $1 AND message_id = $2 AND revision < $3
               ORDER BY revision DESC
               LIMIT $4"#,
            channel,
            id,
            before.unwrap_or(i32::MAX),
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Revision {
                revision: r.revision,
                editor: r.editor_id,
                key_id: r.key_id,
                body_ct: r.body_ct,
                body_nonce: r.body_nonce,
                replaced_at_ms: r.replaced_ms,
            })
            .collect())
    }
}
