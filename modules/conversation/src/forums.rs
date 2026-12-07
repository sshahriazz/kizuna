//! Forums (slice 9.5; docs/03 §5.4): a forum channel's posts are threads
//! with no root message (the post's first message is the thread's own
//! first), titled in `channels.name`, with some of the forum's tags
//! (`thread_tags`) and maybe a pin (`pinned_at`). A forum's tags
//! (`forum_tags`) are ordered, one name per forum whatever its case.
//!
//! Who may do what is the app's to check; these keep the rows.

use kizuna_contract_authz::tuple::Tuple;
use sqlx::PgConnection;
use uuid::Uuid;

use super::threads::parent_fact;
use super::{Conversation, Error, Thread};

/// A forum's tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub id: Uuid,
    pub name: String,
    pub emoji: String,
    pub position: i32,
}

/// A tag as asked for (a new one has no id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedTag {
    pub id: Option<Uuid>,
    pub name: String,
    pub emoji: String,
}

/// A post as stored: its thread, title, tags (in the forum's order) and
/// pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Post {
    pub thread: Thread,
    pub title: String,
    pub tags: Vec<Uuid>,
    pub pinned_at_ms: Option<i64>,
}

/// A post to make (checked by the caller, but for its tags).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPost {
    pub id: Uuid,
    pub forum: Uuid,
    pub workspace: Uuid,
    pub title: String,
    pub tags: Vec<Uuid>,
    pub by: Uuid,
}

/// What [`Conversation::update_post_in`] changes; `None` stays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PostChange {
    pub title: Option<String>,
    pub tags: Option<Vec<Uuid>>,
    pub pinned: Option<bool>,
}

/// Why a post or a forum's tags weren't written.
#[derive(Debug)]
pub enum ForumError {
    /// A tag isn't the forum's.
    NoSuchTag,
    /// Two tags of one name.
    TagTaken,
    Database(Error),
}

impl From<sqlx::Error> for ForumError {
    fn from(e: sqlx::Error) -> Self {
        match &e {
            sqlx::Error::Database(d) if d.is_unique_violation() => Self::TagTaken,
            _ => Self::Database(e.into()),
        }
    }
}

impl From<Error> for ForumError {
    fn from(e: Error) -> Self {
        Self::Database(e)
    }
}

impl Conversation {
    /// Forum `id`'s workspace, if it is a live forum, its row shared-
    /// locked for the caller's transaction (`conn`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn forum_in(conn: &mut PgConnection, id: Uuid) -> Result<Option<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT workspace_id AS "workspace_id!" FROM conversation.channels
               WHERE id = $1 AND kind = 'forum' AND archived_at IS NULL
               FOR SHARE"#,
            id
        )
        .fetch_optional(&mut *conn)
        .await?)
    }

    /// Makes post `new` in the caller's transaction (`conn`): its thread,
    /// its tags (all the forum's, else [`ForumError::NoSuchTag`]) and its
    /// author following it; its parent fact for the caller's authz outbox.
    ///
    /// # Errors
    /// [`ForumError::NoSuchTag`], or the database failed.
    pub async fn create_post_in(
        conn: &mut PgConnection,
        new: &NewPost,
    ) -> Result<(Thread, Tuple), ForumError> {
        let created_ms = sqlx::query_scalar!(
            r#"WITH made AS (
                 INSERT INTO conversation.channels
                   (id, workspace_id, kind, parent_id, name, created_by)
                 VALUES ($1, $2, 'thread', $3, $4, $5)
                 RETURNING id, created_at
               ), follows AS (
                 INSERT INTO conversation.channel_members (channel_id, principal_id)
                 SELECT id, $5 FROM made
               )
               SELECT (extract(epoch FROM created_at) * 1000)::bigint AS "ms!" FROM made"#,
            new.id,
            new.workspace,
            new.forum,
            new.title,
            new.by
        )
        .fetch_one(&mut *conn)
        .await?;
        Self::tag_post_in(conn, new.forum, new.id, &new.tags).await?;
        let thread = Thread {
            id: new.id,
            parent: new.forum,
            root: None,
            workspace: Some(new.workspace),
            created_by: new.by,
            created_at_ms: created_ms,
        };
        Ok((thread, parent_fact(new.id, new.forum)))
    }

    /// Replaces post `post`'s tags with `tags` of forum `forum`.
    async fn tag_post_in(
        conn: &mut PgConnection,
        forum: Uuid,
        post: Uuid,
        tags: &[Uuid],
    ) -> Result<(), ForumError> {
        sqlx::query!(
            "DELETE FROM conversation.thread_tags WHERE thread_id = $1",
            post
        )
        .execute(&mut *conn)
        .await?;
        if tags.is_empty() {
            return Ok(());
        }
        let tagged = sqlx::query!(
            "INSERT INTO conversation.thread_tags (thread_id, tag_id)
             SELECT $1, t.id FROM conversation.forum_tags t
             WHERE t.channel_id = $2 AND t.id = ANY($3)",
            post,
            forum,
            tags
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        if usize::try_from(tagged).unwrap_or(0) != tags.len() {
            return Err(ForumError::NoSuchTag);
        }
        Ok(())
    }

    /// Forum `forum`'s live posts with any of `tags` (none: all), each
    /// with its tags in the forum's order.
    ///
    /// # Errors
    /// The database failed.
    pub async fn posts_of(&self, forum: Uuid, tags: &[Uuid]) -> Result<Vec<Post>, Error> {
        let rows = sqlx::query!(
            r#"SELECT t.id, t.workspace_id, t.created_by, coalesce(t.name, '') AS "title!",
                      (extract(epoch FROM t.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM t.pinned_at) * 1000)::bigint AS pinned_ms,
                      coalesce(
                        (SELECT array_agg(x.tag_id ORDER BY f.position, f.id)
                         FROM conversation.thread_tags x
                         JOIN conversation.forum_tags f ON f.id = x.tag_id
                         WHERE x.thread_id = t.id),
                        '{}') AS "tags!"
               FROM conversation.channels t
               WHERE t.parent_id = $1 AND t.kind = 'thread' AND t.archived_at IS NULL
                 AND (cardinality($2::uuid[]) = 0 OR EXISTS (
                       SELECT 1 FROM conversation.thread_tags x
                       WHERE x.thread_id = t.id AND x.tag_id = ANY($2)))"#,
            forum,
            tags
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Post {
                thread: Thread {
                    id: r.id,
                    parent: forum,
                    root: None,
                    workspace: r.workspace_id,
                    created_by: r.created_by,
                    created_at_ms: r.created_ms,
                },
                title: r.title,
                tags: r.tags,
                pinned_at_ms: r.pinned_ms,
            })
            .collect())
    }

    /// Post `id` of a live forum, its row locked for the caller's
    /// transaction (`conn`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn post_in(conn: &mut PgConnection, id: Uuid) -> Result<Option<Post>, Error> {
        let row = sqlx::query!(
            r#"SELECT t.id, t.parent_id AS "parent_id!", t.workspace_id, t.created_by,
                      coalesce(t.name, '') AS "title!",
                      (extract(epoch FROM t.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM t.pinned_at) * 1000)::bigint AS pinned_ms,
                      coalesce(
                        (SELECT array_agg(x.tag_id ORDER BY f.position, f.id)
                         FROM conversation.thread_tags x
                         JOIN conversation.forum_tags f ON f.id = x.tag_id
                         WHERE x.thread_id = t.id),
                        '{}') AS "tags!"
               FROM conversation.channels t
               JOIN conversation.channels p ON p.id = t.parent_id
                    AND p.kind = 'forum' AND p.archived_at IS NULL
               WHERE t.id = $1 AND t.kind = 'thread' AND t.archived_at IS NULL
               FOR UPDATE OF t"#,
            id
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| Post {
            thread: Thread {
                id: r.id,
                parent: r.parent_id,
                root: None,
                workspace: r.workspace_id,
                created_by: r.created_by,
                created_at_ms: r.created_ms,
            },
            title: r.title,
            tags: r.tags,
            pinned_at_ms: r.pinned_ms,
        }))
    }

    /// Applies `change` to `post` (locked with [`Conversation::post_in`])
    /// in the caller's transaction: the post as it is now, and whether
    /// anything changed.
    ///
    /// # Errors
    /// [`ForumError::NoSuchTag`], or the database failed.
    pub async fn update_post_in(
        conn: &mut PgConnection,
        post: &Post,
        change: &PostChange,
    ) -> Result<(Post, bool), ForumError> {
        let mut now = post.clone();
        if let Some(title) = &change.title {
            now.title.clone_from(title);
        }
        if let Some(tags) = &change.tags {
            let mut sorted = tags.clone();
            sorted.sort_unstable();
            sorted.dedup();
            let mut had = post.tags.clone();
            had.sort_unstable();
            if sorted != had {
                Self::tag_post_in(conn, post.thread.parent, post.thread.id, &sorted).await?;
            }
        }
        let pin = change.pinned.filter(|p| *p != post.pinned_at_ms.is_some());
        let pinned_ms = sqlx::query_scalar!(
            r#"UPDATE conversation.channels
               SET name = $2,
                   pinned_at = CASE WHEN $3::boolean IS NULL THEN pinned_at
                                    WHEN $3 THEN now() ELSE NULL END,
                   updated_at = now()
               WHERE id = $1
               RETURNING (extract(epoch FROM pinned_at) * 1000)::bigint"#,
            post.thread.id,
            now.title,
            pin
        )
        .fetch_one(&mut *conn)
        .await?;
        now.pinned_at_ms = pinned_ms;
        let fresh = Self::post_in(conn, post.thread.id)
            .await?
            .ok_or_else(|| Error::Database("the post went".into()))?;
        now.tags = fresh.tags;
        let changed = now != *post;
        Ok((now, changed))
    }

    /// Forum `forum`'s tags, in order.
    ///
    /// # Errors
    /// The database failed.
    pub async fn tags_of(&self, forum: Uuid) -> Result<Vec<Tag>, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::tags_in(&mut conn, forum).await
    }

    async fn tags_in(conn: &mut PgConnection, forum: Uuid) -> Result<Vec<Tag>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, name, coalesce(emoji, '') AS "emoji!", position
               FROM conversation.forum_tags WHERE channel_id = $1
               ORDER BY position, id"#,
            forum
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Tag {
                id: r.id,
                name: r.name,
                emoji: r.emoji,
                position: r.position,
            })
            .collect())
    }

    /// Replaces forum `forum`'s tags with `wanted`, in order, in the
    /// caller's transaction (its row locked with
    /// [`Conversation::forum_in`]): a tag with an id of the forum's is
    /// kept and renamed, one without is new, one left out goes (and off
    /// its posts). The tags now, and whether anything changed.
    ///
    /// # Errors
    /// [`ForumError::NoSuchTag`] for an id not the forum's,
    /// [`ForumError::TagTaken`] for two of one name, or the database
    /// failed.
    pub async fn set_tags_in(
        conn: &mut PgConnection,
        forum: Uuid,
        wanted: &[WantedTag],
    ) -> Result<(Vec<Tag>, bool), ForumError> {
        let before = Self::tags_in(conn, forum).await?;
        if wanted
            .iter()
            .filter_map(|w| w.id)
            .any(|id| !before.iter().any(|t| t.id == id))
        {
            return Err(ForumError::NoSuchTag);
        }
        let keep: Vec<Uuid> = wanted.iter().filter_map(|w| w.id).collect();
        sqlx::query!(
            "DELETE FROM conversation.forum_tags WHERE channel_id = $1 AND NOT (id = ANY($2))",
            forum,
            &keep
        )
        .execute(&mut *conn)
        .await?;
        // Names move in two steps, so a swap of two names isn't a clash.
        sqlx::query!(
            "UPDATE conversation.forum_tags SET name = replace(id::text, '-', '') WHERE channel_id = $1",
            forum
        )
        .execute(&mut *conn)
        .await?;
        let ids: Vec<Uuid> = wanted
            .iter()
            .map(|w| w.id.unwrap_or_else(Uuid::now_v7))
            .collect();
        let names: Vec<String> = wanted.iter().map(|w| w.name.clone()).collect();
        let emojis: Vec<String> = wanted.iter().map(|w| w.emoji.clone()).collect();
        let positions: Vec<i32> = (0..).take(wanted.len()).collect();
        sqlx::query!(
            "INSERT INTO conversation.forum_tags (id, channel_id, name, emoji, position)
             SELECT w.id, $1, w.name, nullif(w.emoji, ''), w.position
             FROM unnest($2::uuid[], $3::text[], $4::text[], $5::int[])
                  AS w(id, name, emoji, position)
             ON CONFLICT (id) DO UPDATE
               SET name = excluded.name, emoji = excluded.emoji, position = excluded.position",
            forum,
            &ids,
            &names,
            &emojis,
            &positions
        )
        .execute(&mut *conn)
        .await?;
        let after = Self::tags_in(conn, forum).await?;
        let changed = after.len() != before.len()
            || after
                .iter()
                .zip(&before)
                .any(|(a, b)| (&a.id, &a.name, &a.emoji) != (&b.id, &b.name, &b.emoji));
        Ok((after, changed))
    }
}
