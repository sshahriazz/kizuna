//! Followed threads (slice 9.4; docs/03 §5.4): the threads inbox's rows.
//! A follow is a thread's `channel_members` row with `following`; its
//! `joined_at` is where an unread thread never read starts
//! ([`super::threads`] keeps them).

use std::collections::HashSet;

use uuid::Uuid;

use super::{Conversation, Error, Thread};

/// A thread someone follows, and since when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Followed {
    pub thread: Thread,
    pub since_ms: i64,
}

impl Conversation {
    /// The threads `principal` follows whose parent is live: in
    /// `workspace` and the DMs' when one is named, else all of them. Who
    /// may see them now is the caller's to check.
    ///
    /// # Errors
    /// The database failed.
    pub async fn followed_of(
        &self,
        principal: Uuid,
        workspace: Option<Uuid>,
    ) -> Result<Vec<Followed>, Error> {
        let rows = sqlx::query!(
            r#"SELECT t.id, t.parent_id AS "parent_id!", t.root_message_id, t.workspace_id,
                      t.created_by,
                      (extract(epoch FROM t.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM m.joined_at) * 1000)::bigint AS "since_ms!"
               FROM conversation.channel_members m
               JOIN conversation.channels t ON t.id = m.channel_id AND t.kind = 'thread'
                    AND t.archived_at IS NULL
               JOIN conversation.channels p ON p.id = t.parent_id AND p.archived_at IS NULL
               WHERE m.principal_id = $1 AND m.following
                 AND ($2::uuid IS NULL OR t.workspace_id = $2 OR t.workspace_id IS NULL)"#,
            principal,
            workspace
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Followed {
                thread: Thread {
                    id: r.id,
                    parent: r.parent_id,
                    root: r.root_message_id,
                    workspace: r.workspace_id,
                    created_by: r.created_by,
                    created_at_ms: r.created_ms,
                },
                since_ms: r.since_ms,
            })
            .collect())
    }

    /// Those of `threads` that `principal` follows: one probe of the
    /// primary key per thread, none for no threads (a forum's posts; a page
    /// of history's threads, `History.followed`, G107).
    ///
    /// # Errors
    /// The database failed.
    pub async fn followed_among(
        &self,
        principal: Uuid,
        threads: &[Uuid],
    ) -> Result<HashSet<Uuid>, Error> {
        if threads.is_empty() {
            return Ok(HashSet::new());
        }
        Ok(sqlx::query_scalar!(
            "SELECT channel_id FROM conversation.channel_members
             WHERE principal_id = $1 AND channel_id = ANY($2) AND following",
            principal,
            threads
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect())
    }
}
