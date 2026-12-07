//! Threads (slice 9.3; ADR 011, docs/03 §5.4): a thread is a channel of
//! kind `thread` under one message of its parent channel (`parent_id`,
//! `root_message_id`; one per message, `channels_one_thread_per_root`),
//! in its parent's workspace (none for a DM's). Its permissions are its
//! parent's: SpiceDB's `channel#parent` fact, returned for the caller's
//! authz outbox (the parent's aggregate: its workspace, or the DM).
//!
//! Who follows a thread is a `channel_members` row with `following`
//! (posting in it follows it; following can be turned off and on);
//! `joined_at` is when they began following, where their unread starts.
//! Leaving a workspace drops its rows with the workspace's others
//! ([`Conversation::forget_member_in`]).

use kizuna_contract_authz::tuple::{self, Tuple};
use kizuna_contract_conversation::ChannelKind;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Conversation, Error};

/// A channel a thread may be made in, as read for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parent {
    pub id: Uuid,
    /// `None`: a DM or a group DM.
    pub workspace: Option<Uuid>,
    pub kind: ChannelKind,
}

/// A thread to make (checked by the caller).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewThread {
    pub parent: Uuid,
    pub root: Uuid,
    pub workspace: Option<Uuid>,
    pub by: Uuid,
}

/// A thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    pub id: Uuid,
    pub parent: Uuid,
    /// The message it is under.
    pub root: Option<Uuid>,
    pub workspace: Option<Uuid>,
    pub created_by: Uuid,
    pub created_at_ms: i64,
}

/// `thread`'s parent fact.
pub(crate) fn parent_fact(thread: Uuid, parent: Uuid) -> Tuple {
    tuple::thread_parent(&thread.to_string(), &parent.to_string())
}

impl Conversation {
    /// Channel `id` if a thread may be made in it: a live text or
    /// announcement channel of a workspace, or a DM or group DM (not a
    /// thread, a forum or anything archived).
    ///
    /// # Errors
    /// The database failed.
    pub async fn thread_parent_in(
        conn: &mut PgConnection,
        id: Uuid,
    ) -> Result<Option<Parent>, Error> {
        let row = sqlx::query!(
            r#"SELECT id, workspace_id, kind FROM conversation.channels
               WHERE id = $1 AND archived_at IS NULL
                 AND kind IN ('text', 'announcement', 'dm', 'group_dm')"#,
            id
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| Parent {
            id: r.id,
            workspace: r.workspace_id,
            kind: ChannelKind::from_db(&r.kind),
        }))
    }

    /// The thread under `new.root`, made if there is none, in the caller's
    /// transaction: whether it was made now and, if so, its parent fact
    /// for the caller's authz outbox. Its maker follows a new one.
    ///
    /// # Errors
    /// The database failed.
    pub async fn create_thread_in(
        conn: &mut PgConnection,
        new: &NewThread,
    ) -> Result<(Thread, Option<Tuple>), Error> {
        let id = Uuid::now_v7();
        let made = sqlx::query_scalar!(
            r#"WITH made AS (
                 INSERT INTO conversation.channels
                   (id, workspace_id, kind, parent_id, root_message_id, created_by)
                 VALUES ($1, $2, 'thread', $3, $4, $5)
                 ON CONFLICT (parent_id, root_message_id)
                   WHERE kind = 'thread' AND root_message_id IS NOT NULL
                   DO NOTHING
                 RETURNING id
               ), follows AS (
                 INSERT INTO conversation.channel_members (channel_id, principal_id)
                 SELECT made.id, $5 FROM made
               )
               SELECT count(*) AS "made!" FROM made"#,
            id,
            new.workspace,
            new.parent,
            new.root,
            new.by
        )
        .fetch_one(&mut *conn)
        .await?
            > 0;
        let thread = Self::thread_under_in(conn, new.parent, new.root)
            .await?
            .ok_or_else(|| Error::Database("the thread went".into()))?;
        let fact = made.then(|| parent_fact(thread.id, thread.parent));
        Ok((thread, fact))
    }

    /// The thread under message `root` of `parent`, if it has one.
    ///
    /// # Errors
    /// The database failed.
    pub async fn thread_under_in(
        conn: &mut PgConnection,
        parent: Uuid,
        root: Uuid,
    ) -> Result<Option<Thread>, Error> {
        let row = sqlx::query!(
            r#"SELECT id, parent_id AS "parent_id!", root_message_id, workspace_id, created_by,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!"
               FROM conversation.channels
               WHERE parent_id = $1 AND root_message_id = $2 AND kind = 'thread'"#,
            parent,
            root
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| Thread {
            id: r.id,
            parent: r.parent_id,
            root: r.root_message_id,
            workspace: r.workspace_id,
            created_by: r.created_by,
            created_at_ms: r.created_ms,
        }))
    }

    /// Thread `id`, if it is one and neither it nor its parent is
    /// archived.
    ///
    /// # Errors
    /// The database failed.
    pub async fn thread(&self, id: Uuid) -> Result<Option<Thread>, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::thread_in(&mut conn, id).await
    }

    /// The same, in the caller's transaction (`conn`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn thread_in(conn: &mut PgConnection, id: Uuid) -> Result<Option<Thread>, Error> {
        let row = sqlx::query!(
            r#"SELECT t.id, t.parent_id AS "parent_id!", t.root_message_id, t.workspace_id,
                      t.created_by,
                      (extract(epoch FROM t.created_at) * 1000)::bigint AS "created_ms!"
               FROM conversation.channels t
               JOIN conversation.channels p ON p.id = t.parent_id AND p.archived_at IS NULL
               WHERE t.id = $1 AND t.kind = 'thread' AND t.archived_at IS NULL"#,
            id
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| Thread {
            id: r.id,
            parent: r.parent_id,
            root: r.root_message_id,
            workspace: r.workspace_id,
            created_by: r.created_by,
            created_at_ms: r.created_ms,
        }))
    }

    /// `principal` follows thread `id`, or stops (in the caller's
    /// transaction, `conn`); whether that changed anything. Following
    /// again keeps when they first began (where their unread starts).
    ///
    /// # Errors
    /// The database failed.
    pub async fn follow_in(
        conn: &mut PgConnection,
        id: Uuid,
        principal: Uuid,
        following: bool,
    ) -> Result<bool, Error> {
        let done = if following {
            sqlx::query!(
                "INSERT INTO conversation.channel_members (channel_id, principal_id)
                 VALUES ($1, $2)
                 ON CONFLICT (channel_id, principal_id) DO UPDATE SET following = true
                 WHERE NOT conversation.channel_members.following",
                id,
                principal
            )
            .execute(&mut *conn)
            .await?
        } else {
            sqlx::query!(
                "UPDATE conversation.channel_members SET following = false
                 WHERE channel_id = $1 AND principal_id = $2 AND following",
                id,
                principal
            )
            .execute(&mut *conn)
            .await?
        };
        Ok(done.rows_affected() > 0)
    }

    /// Whether `principal` follows thread `id`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn follows(&self, id: Uuid, principal: Uuid) -> Result<bool, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM conversation.channel_members
                WHERE channel_id = $1 AND principal_id = $2 AND following) AS "f!""#,
            id,
            principal
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// Those of `people` who follow thread `id`: one range of the primary
    /// key.
    ///
    /// # Errors
    /// The database failed.
    pub async fn followers_among(&self, id: Uuid, people: &[Uuid]) -> Result<Vec<Uuid>, Error> {
        if people.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_scalar!(
            "SELECT principal_id FROM conversation.channel_members
             WHERE channel_id = $1 AND principal_id = ANY($2) AND following",
            id,
            people
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// The threads in channels of `aggregate` (a workspace, or a DM or
    /// group DM) and their parent facts, for the reconcile.
    ///
    /// # Errors
    /// The database failed.
    pub async fn thread_facts(&self, aggregate: Uuid) -> Result<(Vec<Uuid>, Vec<Tuple>), Error> {
        let rows = sqlx::query!(
            r#"SELECT t.id, t.parent_id AS "parent_id!"
               FROM conversation.channels p
               JOIN conversation.channels t ON t.parent_id = p.id AND t.kind = 'thread'
               WHERE (p.workspace_id = $1 AND p.kind <> 'thread')
                  OR (p.id = $1 AND p.kind IN ('dm', 'group_dm'))
               ORDER BY t.id"#,
            aggregate
        )
        .fetch_all(&self.pool)
        .await?;
        let facts = rows
            .iter()
            .map(|r| parent_fact(r.id, r.parent_id))
            .collect();
        Ok((rows.into_iter().map(|r| r.id).collect(), facts))
    }
}
