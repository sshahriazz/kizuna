//! A forum's posts in stored order (follow-up to 9.5; docs/03 §5.4): each
//! post keeps what the grid sorts by (`created_ms`, `activity_ms`,
//! `reply_count`, `vote_count`), one keyset index per sort, so a page
//! reads only its rows. The app keeps the keys in the transactions that
//! change them: [`Conversation::post_written_in`] for every message
//! written in a post, [`Conversation::post_deleted_in`] for one deleted and
//! [`Conversation::post_voted_in`] for a 👍 on its first message. Each is a
//! no-op for any other channel.

use sqlx::PgConnection;
use uuid::Uuid;

use super::{Conversation, Error, Post, Thread};

/// What a forum's posts are ordered by (after the pinned ones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostOrder {
    /// The last message's time.
    Activity,
    /// The post's own time.
    Newest,
    /// Its live messages but the first.
    Replies,
    /// 👍 on its first message.
    Votes,
}

/// A post's place in an order: pinned, the order's value, its id (all
/// descending). A page goes on after the last one's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PostAt {
    pub pinned: bool,
    pub key: i64,
    pub id: Uuid,
}

impl PostAt {
    /// Before every post: where the first page starts.
    const START: Self = Self {
        pinned: true,
        key: i64::MAX,
        id: Uuid::max(),
    };
}

/// One order's page: the same statement but for the key's column, which
/// the index and the cursor compare (`$3`, `$4`, `$5`).
macro_rules! page {
    ($pool:expr, $key:tt, $forum:expr, $tags:expr, $after:expr, $limit:expr) => {{
        let rows = sqlx::query!(
            r#"SELECT t.id, t.workspace_id, t.created_by, coalesce(t.name, '') AS "title!",
                      (extract(epoch FROM t.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM t.pinned_at) * 1000)::bigint AS pinned_ms,
                      "#
                + $key
                + r#"::bigint AS "key!",
                      coalesce(
                        (SELECT array_agg(x.tag_id ORDER BY f.position, f.id)
                         FROM conversation.thread_tags x
                         JOIN conversation.forum_tags f ON f.id = x.tag_id
                         WHERE x.thread_id = t.id),
                        '{}') AS "tags!"
               FROM conversation.channels t
               WHERE t.parent_id = $1 AND t.kind = 'thread' AND t.root_message_id IS NULL
                 AND t.archived_at IS NULL
                 AND (cardinality($2::uuid[]) = 0 OR EXISTS (
                       SELECT 1 FROM conversation.thread_tags x
                       WHERE x.thread_id = t.id AND x.tag_id = ANY($2)))
                 AND ((t.pinned_at IS NOT NULL), "#
                + $key
                + r#", t.id)
                     < ($3::bool, $4::bigint, $5::uuid)
               ORDER BY (t.pinned_at IS NOT NULL) DESC, "#
                + $key
                + r#" DESC, t.id DESC
               LIMIT $6"#,
            $forum,
            $tags,
            $after.pinned,
            $after.key,
            $after.id,
            $limit
        )
        .fetch_all($pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                let at = PostAt {
                    pinned: r.pinned_ms.is_some(),
                    key: r.key,
                    id: r.id,
                };
                let post = Post {
                    thread: Thread {
                        id: r.id,
                        parent: $forum,
                        root: None,
                        workspace: r.workspace_id,
                        created_by: r.created_by,
                        created_at_ms: r.created_ms,
                    },
                    title: r.title,
                    tags: r.tags,
                    pinned_at_ms: r.pinned_ms,
                };
                (post, at)
            })
            .collect()
    }};
}

impl Conversation {
    /// Up to `limit` of forum `forum`'s live posts with any of `tags`
    /// (none: all) in `order`, after `after` (none: from the first), each
    /// with its tags in the forum's order and its place.
    ///
    /// # Errors
    /// The database failed.
    pub async fn posts_page(
        &self,
        forum: Uuid,
        tags: &[Uuid],
        order: PostOrder,
        after: Option<PostAt>,
        limit: i64,
    ) -> Result<Vec<(Post, PostAt)>, Error> {
        let after = after.unwrap_or(PostAt::START);
        let pool = &self.pool;
        Ok(match order {
            PostOrder::Activity => page!(pool, "t.activity_ms", forum, tags, after, limit),
            PostOrder::Newest => page!(pool, "t.created_ms", forum, tags, after, limit),
            PostOrder::Replies => page!(pool, "t.reply_count", forum, tags, after, limit),
            PostOrder::Votes => page!(pool, "t.vote_count", forum, tags, after, limit),
        })
    }

    /// In the transaction that wrote message `last` in `channel` (now
    /// `message_count` live there): a post's activity and replies.
    ///
    /// # Errors
    /// The database failed.
    pub async fn post_written_in(
        conn: &mut PgConnection,
        channel: Uuid,
        last_ms: i64,
        message_count: i32,
    ) -> Result<(), Error> {
        sqlx::query!(
            "UPDATE conversation.channels
             SET activity_ms = $2, reply_count = GREATEST($3 - 1, 0)
             WHERE id = $1 AND kind = 'thread' AND root_message_id IS NULL",
            channel,
            last_ms,
            message_count
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    /// In the transaction that deleted a message of `channel` (now
    /// `message_count` live there; `first`: its first, whose votes go with
    /// it): a post's replies, and votes.
    ///
    /// # Errors
    /// The database failed.
    pub async fn post_deleted_in(
        conn: &mut PgConnection,
        channel: Uuid,
        message_count: i32,
        first: bool,
    ) -> Result<(), Error> {
        sqlx::query!(
            "UPDATE conversation.channels
             SET reply_count = GREATEST($2 - 1, 0),
                 vote_count = CASE WHEN $3 THEN 0 ELSE vote_count END
             WHERE id = $1 AND kind = 'thread' AND root_message_id IS NULL",
            channel,
            message_count,
            first
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    /// In the transaction that changed the votes on `channel`'s first
    /// message (now `votes`): a post's votes.
    ///
    /// # Errors
    /// The database failed.
    pub async fn post_voted_in(
        conn: &mut PgConnection,
        channel: Uuid,
        votes: i32,
    ) -> Result<(), Error> {
        sqlx::query!(
            "UPDATE conversation.channels SET vote_count = $2
             WHERE id = $1 AND kind = 'thread' AND root_message_id IS NULL",
            channel,
            votes
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }
}
