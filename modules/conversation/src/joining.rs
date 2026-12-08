//! Joined and hidden channels (slice 5.2; docs/design/workspace-kinds.md
//! §2): what a person's sidebar lists, never who may see a channel (that
//! is its access list, access's).
//!
//! - **Joined** (a team's JOINED list): `channel_members` rows, as DM
//!   participants are. The default channel needs no row: everyone is in it.
//! - **Hidden** (a community's ALL list): `hidden_channels` rows.
//! - Leaving a workspace drops both for its channels
//!   ([`Conversation::forget_member_in`], in the leave's transaction).

use std::collections::{HashMap, HashSet};

use kizuna_contract_conversation::ChannelKind;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{Channel, Conversation, Error};

impl Conversation {
    /// Channel `id` of a workspace, when it exists and isn't archived (not
    /// a thread or a DM).
    ///
    /// # Errors
    /// The database failed.
    pub async fn channel(&self, id: Uuid) -> Result<Option<Channel>, Error> {
        let row = sqlx::query!(
            r#"SELECT id, workspace_id AS "workspace_id!", kind, category_id,
                      name AS "name!", coalesce(topic, '') AS "topic!", position, created_by,
                      (extract(epoch FROM created_at) * 1000)::bigint AS "created_ms!",
                      slowmode_seconds
               FROM conversation.channels
               WHERE id = $1 AND archived_at IS NULL AND workspace_id IS NOT NULL
                 AND kind IN ('text', 'announcement', 'forum') AND name IS NOT NULL"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Channel {
            id: r.id,
            workspace_id: r.workspace_id,
            kind: ChannelKind::from_db(&r.kind),
            category_id: r.category_id,
            name: r.name,
            topic: r.topic,
            position: r.position,
            created_by: r.created_by,
            created_at_ms: r.created_ms,
            slowmode_seconds: r.slowmode_seconds,
        }))
    }

    /// Puts each of `people` in each of `channels` (in the caller's
    /// transaction); those in already stay as they were. How many joins
    /// were new.
    ///
    /// # Errors
    /// The database failed.
    pub async fn join_all_in(
        conn: &mut PgConnection,
        channels: &[Uuid],
        people: &[Uuid],
    ) -> Result<u64, Error> {
        if channels.is_empty() || people.is_empty() {
            return Ok(0);
        }
        Ok(sqlx::query!(
            "INSERT INTO conversation.channel_members (channel_id, principal_id)
             SELECT c, p FROM unnest($1::uuid[]) c CROSS JOIN unnest($2::uuid[]) p
             ON CONFLICT (channel_id, principal_id) DO NOTHING",
            channels,
            people
        )
        .execute(&mut *conn)
        .await?
        .rows_affected())
    }

    /// Takes `principal` out of `channel`'s members; whether they were in.
    ///
    /// # Errors
    /// The database failed.
    pub async fn leave(&self, channel: Uuid, principal: Uuid) -> Result<bool, Error> {
        let gone = sqlx::query!(
            "DELETE FROM conversation.channel_members WHERE channel_id = $1 AND principal_id = $2",
            channel,
            principal
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(gone > 0)
    }

    /// The channels of `workspace` that `principal` joined.
    ///
    /// # Errors
    /// The database failed.
    pub async fn joined(&self, principal: Uuid, workspace: Uuid) -> Result<HashSet<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT m.channel_id FROM conversation.channel_members m
             JOIN conversation.channels c ON c.id = m.channel_id
             WHERE m.principal_id = $1 AND c.workspace_id = $2",
            principal,
            workspace
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect())
    }

    /// Up to `limit` of the channels `principal` is a member of anywhere:
    /// joined channels, private ones they were added to, DMs and group
    /// DMs, followed threads (message search ranks these first, 12.2).
    /// One range of `channel_members_by_principal`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn member_of(&self, principal: Uuid, limit: i64) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT channel_id FROM conversation.channel_members
             WHERE principal_id = $1 ORDER BY joined_at DESC LIMIT $2",
            principal,
            limit
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// How many people joined each of `channels` (those with nobody are
    /// left out). One range of the primary key per channel.
    ///
    /// # Errors
    /// The database failed.
    pub async fn joined_counts(&self, channels: &[Uuid]) -> Result<HashMap<Uuid, i64>, Error> {
        if channels.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            r#"SELECT channel_id, count(*) AS "n!" FROM conversation.channel_members
               WHERE channel_id = ANY($1) GROUP BY channel_id"#,
            channels
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.channel_id, r.n)).collect())
    }

    /// Who joined `channel`, at most `limit`, longest-standing first.
    ///
    /// # Errors
    /// The database failed.
    pub async fn joined_members(&self, channel: Uuid, limit: i64) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT principal_id FROM conversation.channel_members
             WHERE channel_id = $1 ORDER BY joined_at, principal_id LIMIT $2",
            channel,
            limit
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Hides `channel` from `principal`'s sidebar, or shows it again;
    /// whether that changed anything.
    ///
    /// # Errors
    /// The database failed.
    pub async fn hide(&self, principal: Uuid, channel: Uuid, hidden: bool) -> Result<bool, Error> {
        let changed = if hidden {
            sqlx::query!(
                "INSERT INTO conversation.hidden_channels (principal_id, channel_id)
                 VALUES ($1, $2) ON CONFLICT (principal_id, channel_id) DO NOTHING",
                principal,
                channel
            )
            .execute(&self.pool)
            .await?
        } else {
            sqlx::query!(
                "DELETE FROM conversation.hidden_channels
                 WHERE principal_id = $1 AND channel_id = $2",
                principal,
                channel
            )
            .execute(&self.pool)
            .await?
        };
        Ok(changed.rows_affected() > 0)
    }

    /// The channels of `workspace` that `principal` hid.
    ///
    /// # Errors
    /// The database failed.
    pub async fn hidden(&self, principal: Uuid, workspace: Uuid) -> Result<HashSet<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT h.channel_id FROM conversation.hidden_channels h
             JOIN conversation.channels c ON c.id = h.channel_id
             WHERE h.principal_id = $1 AND c.workspace_id = $2",
            principal,
            workspace
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect())
    }

    /// Drops `principal`'s joined and hidden channels of `workspace` and
    /// the threads there they follow (9.3: a workspace channel's thread is
    /// the workspace's), in the caller's transaction: they left it. DMs
    /// aren't a workspace's and stay.
    ///
    /// # Errors
    /// The database failed.
    pub async fn forget_member_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<(), Error> {
        sqlx::query!(
            "DELETE FROM conversation.channel_members m USING conversation.channels c
             WHERE m.principal_id = $1 AND c.id = m.channel_id AND c.workspace_id = $2",
            principal,
            workspace
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "DELETE FROM conversation.hidden_channels h USING conversation.channels c
             WHERE h.principal_id = $1 AND c.id = h.channel_id AND c.workspace_id = $2",
            principal,
            workspace
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    /// When this schema began keeping joined channels (`joining_began`, as
    /// Postgres text): teams made before it are the 5.2 backfill's.
    ///
    /// # Errors
    /// The database failed.
    pub async fn joining_began(pool: &PgPool) -> Result<String, Error> {
        Ok(
            sqlx::query_scalar!(r#"SELECT at::text AS "at!" FROM conversation.joining_began"#)
                .fetch_one(pool)
                .await?,
        )
    }
}
