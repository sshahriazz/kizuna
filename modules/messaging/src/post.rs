//! Writing a message ([`Messaging::post`]): the head bump, the message
//! and its event in one statement, in the caller's transaction.
//!
//! - **Replies** (7.2): the original is read in the same statement, which
//!   writes nothing if it isn't in the channel, and comes back sealed so
//!   the reply is delivered with its quote at no extra read.
//! - **Mentions** (7.4) are stored as the app checked them. One that
//!   counts on read (`@channel` or a role) moves the head's
//!   `last_broad_mention_seq` to the message's seq, so readers count only
//!   channels where that is past what they've read (docs/03 §5.6).

use sqlx::PgConnection;

use crate::threads::RECENT_AUTHORS;
use crate::{BODY_FORMAT_PROTO, Error, FLAG_FROM_THREAD};
use crate::{EventKind, Head, Messaging, NewMessage, Posted, Row, Stored};

impl Messaging {
    /// Writes `new` as the channel's next message, in the caller's
    /// transaction: the head is bumped (made by the first message) and its
    /// row stays locked until commit, so concurrent posts to one channel
    /// queue there and get dense, ordered `seq`s. The change goes into the
    /// event log too (`channel_events`, for resync: [`Messaging::deltas`]).
    /// A reply is written only if the message it replies to is in the
    /// channel, read in the same statement and returned with the head.
    ///
    /// The idempotency row of slice 6.3 goes first in this transaction.
    ///
    /// # Errors
    /// [`Error::NoSuchReply`] (nothing written); the database failed (a
    /// repeated id included).
    pub async fn post(conn: &mut PgConnection, new: &NewMessage<'_>) -> Result<Posted, Error> {
        let m = &new.mentions;
        let row = sqlx::query!(
            r#"WITH target AS (
                 SELECT channel_id, id, seq, author_id, kind, reply_to_id, key_id, body_ct,
                        body_nonce, body_format, mention_user_ids, mention_role_ids,
                        mention_everyone, mention_here, attachment_ids, thread_id, flags,
                        (extract(epoch FROM created_at) * 1000)::bigint AS created_ms,
                        (extract(epoch FROM edited_at) * 1000)::bigint AS edited_ms
                 FROM messaging.messages
                 WHERE channel_id = $1 AND id = $11 AND deleted_at IS NULL
               ), head AS (
                 INSERT INTO messaging.channel_heads AS h
                   (channel_id, workspace_id, last_seq, last_message_seq, last_message_id,
                    message_count, last_broad_mention_seq, recent_author_ids)
                 SELECT $1, $2, 1, 1, $3, 1,
                        CASE WHEN $14 OR cardinality($13::uuid[]) > 0 THEN 1 ELSE 0 END,
                        ARRAY[$4::uuid]
                 WHERE $11::uuid IS NULL OR EXISTS (SELECT 1 FROM target)
                 ON CONFLICT (channel_id) DO UPDATE
                   SET last_seq         = h.last_seq + 1,
                       last_message_seq = h.last_seq + 1,
                       last_message_id  = EXCLUDED.last_message_id,
                       message_count    = h.message_count + 1,
                       last_broad_mention_seq =
                         CASE WHEN $14 OR cardinality($13::uuid[]) > 0
                              THEN h.last_seq + 1 ELSE h.last_broad_mention_seq END,
                       -- The last few distinct writers, newest first (9.3).
                       recent_author_ids =
                         (ARRAY[$4::uuid] || array_remove(h.recent_author_ids, $4::uuid))[1:$18],
                       updated_at       = now()
                 RETURNING h.workspace_id, h.last_seq, h.last_message_seq, h.message_count,
                           h.pin_count
               ), msg AS (
                 INSERT INTO messaging.messages
                   (channel_id, id, seq, author_id, kind, reply_to_id, key_id, body_ct,
                    body_nonce, body_format, mention_user_ids, mention_role_ids,
                    mention_everyone, mention_here, attachment_ids, thread_id, flags)
                 SELECT $1, $3, head.last_seq, $4, $5, $11, $6, $7, $8, $9, $12, $13, $14, $15,
                        $16, $17, CASE WHEN $17::uuid IS NULL THEN 0 ELSE $19 END
                 FROM head
                 RETURNING seq
               ), ev AS (
                 INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
                 SELECT $1, msg.seq, $10, $3 FROM msg
               )
               SELECT head.workspace_id, head.last_seq AS "last_seq!",
                      head.last_message_seq AS "last_message_seq!",
                      head.message_count AS "message_count!",
                      head.pin_count AS "pin_count!",
                      t.id AS "q_id?", t.seq AS "q_seq?", t.author_id AS "q_author_id?",
                      t.kind AS "q_kind?", t.reply_to_id AS "q_reply_to_id?",
                      t.key_id AS "q_key_id?", t.body_ct AS "q_body_ct?",
                      t.body_nonce AS "q_body_nonce?", t.body_format AS "q_body_format?",
                      t.mention_user_ids AS "q_mention_user_ids?",
                      t.mention_role_ids AS "q_mention_role_ids?",
                      t.mention_everyone AS "q_mention_everyone?",
                      t.mention_here AS "q_mention_here?",
                      t.attachment_ids AS "q_attachment_ids?",
                      t.created_ms AS "q_created_ms?",
                      t.edited_ms AS "q_edited_ms?",
                      t.thread_id AS "q_thread_id?", t.flags AS "q_flags?"
               FROM head JOIN msg ON msg.seq = head.last_seq
               LEFT JOIN target t ON true"#,
            new.channel,
            new.workspace,
            new.id,
            new.author,
            new.kind.as_db(),
            new.key_id,
            new.body_ct,
            new.body_nonce,
            BODY_FORMAT_PROTO,
            EventKind::Created.as_db(),
            new.reply_to,
            &m.users,
            &m.roles,
            m.everyone,
            m.here,
            new.attachments,
            new.sent_from_thread,
            i32::try_from(RECENT_AUTHORS).unwrap_or(3),
            FLAG_FROM_THREAD
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NoSuchReply)?;
        // The original's columns are all NOT NULL: present together with
        // its id.
        let quoted = row.q_id.map(|id| {
            Stored::from(Row {
                channel_id: new.channel,
                id,
                seq: row.q_seq.unwrap_or_default(),
                author_id: row.q_author_id.unwrap_or_default(),
                kind: row.q_kind.unwrap_or_default(),
                reply_to_id: row.q_reply_to_id,
                key_id: row.q_key_id.unwrap_or_default(),
                body_ct: row.q_body_ct.unwrap_or_default(),
                body_nonce: row.q_body_nonce.unwrap_or_default(),
                body_format: row.q_body_format.unwrap_or_default(),
                mention_user_ids: row.q_mention_user_ids.unwrap_or_default(),
                mention_role_ids: row.q_mention_role_ids.unwrap_or_default(),
                mention_everyone: row.q_mention_everyone.unwrap_or_default(),
                mention_here: row.q_mention_here.unwrap_or_default(),
                attachment_ids: row.q_attachment_ids.unwrap_or_default(),
                created_ms: row.q_created_ms.unwrap_or_default(),
                edited_ms: row.q_edited_ms,
                // Only a message not deleted can be replied to.
                deleted: false,
                // A quote shows the words, not the reactions.
                reaction_emojis: Vec::new(),
                reaction_counts: Vec::new(),
                thread_id: row.q_thread_id,
                flags: row.q_flags.unwrap_or_default(),
            })
        });
        Ok(Posted {
            head: Head {
                channel_id: new.channel,
                workspace_id: row.workspace_id,
                last_seq: row.last_seq,
                last_message_seq: row.last_message_seq,
                last_message_id: Some(new.id),
                message_count: row.message_count,
                pin_count: row.pin_count,
            },
            quoted,
        })
    }

    /// `channel`'s `last_broad_mention_seq`: the seq of its last message
    /// that mentions `@channel` or a role (0: none; `None`: no messages).
    ///
    /// # Errors
    /// The database failed.
    pub async fn last_broad_mention(&self, channel: uuid::Uuid) -> Result<Option<i64>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT last_broad_mention_seq FROM messaging.channel_heads WHERE channel_id = $1",
            channel
        )
        .fetch_optional(&self.pool)
        .await?)
    }
}
