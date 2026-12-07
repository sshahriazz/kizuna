//! Threads (slice 9.3; ADR 011, docs/03 §5.5): a thread is a channel of
//! its own, so its replies are written, read and counted as any channel's.
//! What is particular to threads here:
//!
//! - **The root** ([`Messaging::lock_root_in`],
//!   [`Messaging::start_thread_in`]): the message a thread is under keeps
//!   the thread's id (`thread_id`, flags bit2), set once, as a change of
//!   its channel with its own seq and event ([`EventKind::Threaded`]), so
//!   resync carries it.
//! - **Summaries** ([`Messaging::thread_heads`]): the thread's own head,
//!   kept by each reply in its own statement (`message_count`, the last
//!   message, the last few distinct writers: `recent_author_ids`), read by
//!   primary key for a page's threads; nothing is counted on read.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::events::EventKind;
use crate::{Error, FLAG_HAS_THREAD, Messaging};

/// How many of a thread's latest distinct writers its head keeps (the
/// contract's `RECENT_AUTHORS_MAX`).
pub const RECENT_AUTHORS: usize = 3;

/// A message a thread may go under, as locked for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub author_id: Uuid,
    /// A system message (no thread goes under one).
    pub system: bool,
    /// The thread it has already.
    pub thread: Option<Uuid>,
    /// A copy of a thread's reply (no thread goes under one).
    pub from_thread: bool,
}

/// A thread's head: its summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadHead {
    pub thread: Uuid,
    /// Its live messages: the replies (for a forum post, 9.5, the post's
    /// first message too).
    pub message_count: i32,
    pub last_message_seq: i64,
    pub last_message_id: Option<Uuid>,
    /// The last few distinct writers, newest first.
    pub recent_author_ids: Vec<Uuid>,
}

/// A thread's first message (9.5: a forum post's) and its count of one
/// reaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct First {
    pub thread: Uuid,
    pub id: Uuid,
    pub reactions: i64,
}

impl Messaging {
    /// Message `id` of `channel`, if it is there and not deleted, locked
    /// until the caller's transaction ends (two making its thread at once
    /// queue here).
    ///
    /// # Errors
    /// The database failed.
    pub async fn lock_root_in(
        conn: &mut PgConnection,
        channel: Uuid,
        id: Uuid,
    ) -> Result<Option<Root>, Error> {
        let row = sqlx::query!(
            r#"SELECT author_id, kind, thread_id, flags FROM messaging.messages
               WHERE channel_id = $1 AND id = $2 AND deleted_at IS NULL
               FOR UPDATE"#,
            channel,
            id
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| {
            let from_thread = r.flags & crate::FLAG_FROM_THREAD != 0;
            Root {
                author_id: r.author_id,
                system: r.kind == crate::Kind::System.as_db(),
                thread: r.thread_id.filter(|_| !from_thread),
                from_thread,
            }
        }))
    }

    /// Message `id` of `channel` (locked by [`Messaging::lock_root_in`])
    /// gets `thread`, as the channel's next change: its seq, in the
    /// caller's transaction (the head's `last_seq` moves, not its
    /// `last_message_seq`: nothing new to read). `None` if it had one.
    ///
    /// # Errors
    /// The database failed.
    pub async fn start_thread_in(
        conn: &mut PgConnection,
        channel: Uuid,
        id: Uuid,
        thread: Uuid,
    ) -> Result<Option<i64>, Error> {
        Ok(sqlx::query_scalar!(
            r#"WITH m AS (
                 UPDATE messaging.messages SET thread_id = $3, flags = flags | $4
                 WHERE channel_id = $1 AND id = $2 AND thread_id IS NULL
                 RETURNING id
               ), head AS (
                 UPDATE messaging.channel_heads h
                 SET last_seq = h.last_seq + 1, updated_at = now()
                 FROM m WHERE h.channel_id = $1
                 RETURNING h.last_seq
               ), ev AS (
                 INSERT INTO messaging.channel_events (channel_id, seq, kind, message_id)
                 SELECT $1, head.last_seq, $5, $2 FROM head
               )
               SELECT last_seq AS "seq!" FROM head"#,
            channel,
            id,
            thread,
            FLAG_HAS_THREAD,
            EventKind::Threaded.as_db()
        )
        .fetch_optional(&mut *conn)
        .await?)
    }

    /// The heads of `threads` that have messages (those with none are
    /// left out): one primary-key read for them all.
    ///
    /// # Errors
    /// The database failed.
    pub async fn thread_heads(&self, threads: &[Uuid]) -> Result<Vec<ThreadHead>, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::thread_heads_in(&mut conn, threads).await
    }

    /// The same, in the caller's transaction (`conn`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn thread_heads_in(
        conn: &mut PgConnection,
        threads: &[Uuid],
    ) -> Result<Vec<ThreadHead>, Error> {
        if threads.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            "SELECT channel_id, message_count, last_message_seq, last_message_id,
                    recent_author_ids
             FROM messaging.channel_heads WHERE channel_id = ANY($1)",
            threads
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| ThreadHead {
                thread: r.channel_id,
                message_count: r.message_count,
                last_message_seq: r.last_message_seq,
                last_message_id: r.last_message_id,
                recent_author_ids: r.recent_author_ids,
            })
            .collect())
    }

    /// The first message of each of `threads` that has one (seq 1: a
    /// forum post's, 9.5) with its count of `emoji` reactions (a post's
    /// votes): one primary-key probe each.
    ///
    /// # Errors
    /// The database failed.
    pub async fn firsts(&self, threads: &[Uuid], emoji: &str) -> Result<Vec<First>, Error> {
        if threads.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            r#"SELECT channel_id, id,
                      coalesce((reaction_summary -> $2 ->> 0)::bigint, 0) AS "count!"
               FROM messaging.messages WHERE channel_id = ANY($1) AND seq = 1"#,
            threads,
            emoji
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| First {
                thread: r.channel_id,
                id: r.id,
                reactions: r.count,
            })
            .collect())
    }
}
