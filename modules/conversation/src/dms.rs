//! Direct messages (slice 9.1; docs/03 §5.4): a DM is a channel of kind
//! `dm` with no workspace, its two participants in `channel_members`, one
//! per pair (`dm_pairs`). Who may open one is the app's to check; the
//! participants are SpiceDB's `channel#participant` facts (returned for
//! the caller's authz outbox, the DM's channel as the aggregate).
//!
//! [`Conversation::places`] says where channels are (a workspace, or a DM
//! and its people), for access checks, data keys and delivery.

use std::collections::HashMap;

use kizuna_contract_authz::tuple::{self, Tuple};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Conversation, Error};

/// Where a channel is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// A channel of this workspace.
    Workspace(Uuid),
    /// A DM or a group DM (9.2) and its participants.
    Dm(Vec<Uuid>),
}

impl Place {
    /// The workspace, if it has one.
    #[must_use]
    pub const fn workspace(&self) -> Option<Uuid> {
        match self {
            Self::Workspace(ws) => Some(*ws),
            Self::Dm(_) => None,
        }
    }
}

/// Where a channel is, and whose permissions it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub place: Place,
    /// A thread's parent (9.3): its permissions are its parent's; `None`
    /// for any other channel.
    pub parent: Option<Uuid>,
    /// A forum (9.5): messages go in its posts, not in it.
    pub forum: bool,
    /// Slow mode (10.4), in seconds (0 off): a thread follows its
    /// parent's.
    pub slowmode_seconds: i32,
}

/// A DM as one of its participants has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dm {
    pub channel: Uuid,
    pub created_by: Uuid,
    pub created_at_ms: i64,
    /// When this participant was added (where their unread starts).
    pub joined_at_ms: i64,
    /// Everyone else in it, by id.
    pub others: Vec<Uuid>,
    /// A group DM (9.2), however many are left in it.
    pub group: bool,
    /// A group's name; `None`: none.
    pub name: Option<String>,
}

/// What [`Conversation::open_dm_in`] found or made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub dm: Dm,
    /// Made now (else it was there).
    pub made: bool,
    /// Made now: its participants, for the caller's authz outbox.
    pub facts: Vec<Tuple>,
}

impl Conversation {
    /// Where each of `channels` that exists (and isn't archived) is, and
    /// whose permissions it has: a thread (9.3) is where its parent is
    /// (its workspace, or its DM's people) and has its parent's. A thread
    /// whose parent is archived is left out with it, as are unknown ones.
    ///
    /// # Errors
    /// The database failed.
    pub async fn places(&self, channels: &[Uuid]) -> Result<HashMap<Uuid, Located>, Error> {
        if channels.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            r#"WITH asked AS (
                 SELECT c.id, c.parent_id, coalesce(p.id, c.id) AS home,
                        coalesce(c.workspace_id, p.workspace_id) AS workspace_id,
                        coalesce(p.kind, c.kind) AS home_kind, c.kind = 'forum' AS forum,
                        coalesce(p.slowmode_seconds, c.slowmode_seconds) AS slowmode
                 FROM conversation.channels c
                 LEFT JOIN conversation.channels p ON p.id = c.parent_id
                 WHERE c.id = ANY($1) AND c.archived_at IS NULL AND p.archived_at IS NULL
               )
               SELECT a.id AS "id!", a.parent_id, a.workspace_id, a.forum AS "forum!", a.slowmode AS "slowmode!",
                      array_remove(array_agg(m.principal_id), NULL) AS "people!"
               FROM asked a
               LEFT JOIN conversation.channel_members m
                 ON m.channel_id = a.home AND a.home_kind IN ('dm', 'group_dm')
               WHERE a.workspace_id IS NOT NULL OR a.home_kind IN ('dm', 'group_dm')
               GROUP BY a.id, a.parent_id, a.workspace_id, a.forum, a.slowmode"#,
            channels
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let place = match r.workspace_id {
                    Some(ws) => Place::Workspace(ws),
                    None => Place::Dm(r.people),
                };
                (
                    r.id,
                    Located {
                        place,
                        parent: r.parent_id,
                        forum: r.forum,
                        slowmode_seconds: r.slowmode,
                    },
                )
            })
            .collect())
    }

    /// The DM of `me` and `other` (not the same person), made if there is
    /// none, in the caller's transaction (`conn`). Two opening it at once
    /// get the same one.
    ///
    /// # Errors
    /// The database failed.
    pub async fn open_dm_in(
        conn: &mut PgConnection,
        me: Uuid,
        other: Uuid,
    ) -> Result<Opened, Error> {
        let (low, high) = if me < other { (me, other) } else { (other, me) };
        let id = Uuid::now_v7();
        // One statement: the pair first (a second opener waits on it and
        // does nothing), then the channel and its two participants (a
        // data-modifying WITH always runs to completion); the foreign keys
        // are checked at its end.
        let made = sqlx::query_scalar!(
            r#"WITH pair AS (
                 INSERT INTO conversation.dm_pairs (low_id, high_id, channel_id)
                 VALUES ($1, $2, $3) ON CONFLICT DO NOTHING
                 RETURNING channel_id
               ), made AS (
                 INSERT INTO conversation.channels (id, kind, created_by)
                 SELECT channel_id, 'dm', $4 FROM pair
                 RETURNING id
               ), joined AS (
                 INSERT INTO conversation.channel_members (channel_id, principal_id)
                 SELECT made.id, p FROM made, unnest(ARRAY[$1, $2]::uuid[]) AS p
               )
               SELECT count(*) AS "made!" FROM made"#,
            low,
            high,
            id,
            me
        )
        .fetch_one(&mut *conn)
        .await?
            > 0;
        let row = sqlx::query!(
            r#"SELECT c.id, c.created_by,
                      (extract(epoch FROM c.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM m.joined_at) * 1000)::bigint AS "joined_ms!"
               FROM conversation.dm_pairs p
               JOIN conversation.channels c ON c.id = p.channel_id
               JOIN conversation.channel_members m ON m.channel_id = c.id AND m.principal_id = $3
               WHERE p.low_id = $1 AND p.high_id = $2"#,
            low,
            high,
            me
        )
        .fetch_one(&mut *conn)
        .await?;
        let facts = if made {
            let channel = row.id.to_string();
            [low, high]
                .iter()
                .map(|p| tuple::participant(&channel, &p.to_string()))
                .collect()
        } else {
            Vec::new()
        };
        Ok(Opened {
            dm: Dm {
                channel: row.id,
                created_by: row.created_by,
                created_at_ms: row.created_ms,
                joined_at_ms: row.joined_ms,
                others: vec![other],
                group: false,
                name: None,
            },
            made,
            facts,
        })
    }

    /// Every DM `principal` is in (archived ones left out), in no order.
    ///
    /// # Errors
    /// The database failed.
    pub async fn dms_of(&self, principal: Uuid) -> Result<Vec<Dm>, Error> {
        let rows = sqlx::query!(
            r#"SELECT c.id, c.created_by, c.kind = 'group_dm' AS "group!", c.name,
                      (extract(epoch FROM c.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM m.joined_at) * 1000)::bigint AS "joined_ms!",
                      array_remove(array_agg(o.principal_id ORDER BY o.principal_id), NULL)
                        AS "others!"
               FROM conversation.channel_members m
               JOIN conversation.channels c
                 ON c.id = m.channel_id AND c.kind IN ('dm', 'group_dm') AND c.archived_at IS NULL
               LEFT JOIN conversation.channel_members o
                 ON o.channel_id = c.id AND o.principal_id <> m.principal_id
               WHERE m.principal_id = $1
               GROUP BY c.id, m.joined_at"#,
            principal
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Dm {
                channel: r.id,
                created_by: r.created_by,
                created_at_ms: r.created_ms,
                joined_at_ms: r.joined_ms,
                others: r.others,
                group: r.group,
                name: r.name,
            })
            .collect())
    }

    /// A DM's participants as SpiceDB facts (`channel#participant`), for
    /// the reconcile and a rebuild; none for any other channel or id.
    ///
    /// # Errors
    /// The database failed.
    pub async fn participant_facts(&self, channel: Uuid) -> Result<Vec<Tuple>, Error> {
        let people = sqlx::query_scalar!(
            r#"SELECT m.principal_id
               FROM conversation.channel_members m
               JOIN conversation.channels c
                 ON c.id = m.channel_id AND c.kind IN ('dm', 'group_dm')
               WHERE m.channel_id = $1"#,
            channel
        )
        .fetch_all(&self.pool)
        .await?;
        let id = channel.to_string();
        Ok(people
            .iter()
            .map(|p| tuple::participant(&id, &p.to_string()))
            .collect())
    }
}
