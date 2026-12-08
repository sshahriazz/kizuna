//! A workspace's settings and its owner (slice 4.6): Workspace settings →
//! Overview. In the caller's transaction (ownership moves with its
//! relationship through the authz outbox).

use kizuna_contract_authz::tuple::{self, Tuple};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Directory, Error};

/// What an update sets; `None` leaves it as it is. Checked by the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub name: Option<String>,
    pub description: Option<String>,
    pub icon_colour: Option<i32>,
    /// Back to the default colour.
    pub clear_icon_colour: bool,
    pub default_channel: Option<Uuid>,
    /// A team's default channels (5.2); an empty list clears them.
    pub default_channels: Option<Vec<Uuid>>,
    /// Link cards off, or back on (11.3).
    pub link_cards_off: Option<bool>,
    /// A new icon, or `Some(None)` none (11.5): a picture the caller
    /// checked.
    pub icon: Option<Option<Uuid>>,
    /// Public or private (4.8), as stored (`Visibility::as_db`).
    pub visibility: Option<&'static str>,
    /// A community's category as stored (`Category::as_db`; follow-up of
    /// 4.8); `Some("")` clears it.
    pub category: Option<&'static str>,
    /// A community's primary language, a checked BCP 47 tag (follow-up of
    /// 4.8); `Some("")` clears it.
    pub language: Option<String>,
}

impl Directory {
    /// Applies `changes` to `workspace` (not deleted); whether anything
    /// changed (nothing is written otherwise). One statement under the
    /// row's lock: the given settings merged over the stored ones.
    ///
    /// # Errors
    /// The database failed.
    pub async fn update_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        changes: &Changes,
    ) -> Result<bool, Error> {
        let changed = sqlx::query!(
            "WITH next AS (
               SELECT id, coalesce($2, name) AS name,
                      CASE WHEN $9 THEN $10 ELSE icon_asset_id END AS icon_asset_id,
                      (settings - CASE WHEN $5 THEN 'icon_colour' ELSE '' END)
                        || jsonb_strip_nulls(jsonb_build_object(
                             'description', $3::text,
                             'icon_colour', $4::int,
                             'default_channel_id', $6::uuid,
                             'default_channel_ids', to_jsonb($7::uuid[]),
                             'link_cards_off', $8::bool,
                             'visibility', $11::text,
                             'category', $12::text,
                             'language', $13::text)) AS settings
               FROM directory.workspaces
               WHERE id = $1 AND deleted_at IS NULL
               FOR UPDATE
             )
             UPDATE directory.workspaces w
             SET name = next.name, settings = next.settings,
                 icon_asset_id = next.icon_asset_id, updated_at = now()
             FROM next
             WHERE w.id = next.id
               AND (w.name, w.settings, w.icon_asset_id)
                   IS DISTINCT FROM (next.name, next.settings, next.icon_asset_id)",
            workspace,
            changes.name,
            changes.description,
            changes.icon_colour,
            changes.clear_icon_colour,
            changes.default_channel,
            changes.default_channels.as_deref() as Option<&[Uuid]>,
            changes.link_cards_off,
            changes.icon.is_some(),
            changes.icon.flatten(),
            changes.visibility,
            changes.category,
            changes.language,
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(changed > 0)
    }

    /// `workspace`'s icon now (11.5), its row locked for the caller's
    /// update; `None` also for a workspace that is gone.
    ///
    /// # Errors
    /// The database failed.
    pub async fn icon_in(conn: &mut PgConnection, workspace: Uuid) -> Result<Option<Uuid>, Error> {
        let icon = sqlx::query_scalar!(
            "SELECT icon_asset_id FROM directory.workspaces
             WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
            workspace
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(icon.flatten())
    }

    /// Whether `workspace`'s admins turned link cards off (11.3); a
    /// workspace that is gone has none either.
    ///
    /// # Errors
    /// The database failed.
    pub async fn link_cards_off(&self, workspace: Uuid) -> Result<bool, Error> {
        let off = sqlx::query_scalar!(
            r#"SELECT coalesce((settings ->> 'link_cards_off')::bool, false) AS "off!"
               FROM directory.workspaces WHERE id = $1 AND deleted_at IS NULL"#,
            workspace
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(off.unwrap_or(true))
    }

    /// Takes `channel` out of `workspace`'s default channels (it was
    /// archived, 5.3); whether it was one.
    ///
    /// # Errors
    /// The database failed.
    pub async fn drop_default_channel_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        channel: Uuid,
    ) -> Result<bool, Error> {
        let changed = sqlx::query!(
            "UPDATE directory.workspaces
             SET settings = jsonb_set(settings, '{default_channel_ids}',
                                      (settings -> 'default_channel_ids') - $2::text),
                 updated_at = now()
             WHERE id = $1 AND settings -> 'default_channel_ids' ? $2::text",
            workspace,
            channel.to_string()
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(changed > 0)
    }

    /// Makes `to` the owner of `workspace` if `from` owns it now; the
    /// relationships to delete and to write (the old owner's, the new
    /// one's), or `None` when `from` isn't the owner (nothing changes).
    ///
    /// # Errors
    /// The database failed.
    pub async fn transfer_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        from: Uuid,
        to: Uuid,
    ) -> Result<Option<(Tuple, Tuple)>, Error> {
        let moved = sqlx::query!(
            "UPDATE directory.workspaces SET owner_id = $3, updated_at = now()
             WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL",
            workspace,
            from,
            to
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        let ws = workspace.to_string();
        Ok((moved > 0).then(|| {
            (
                tuple::owner(&ws, &from.to_string()),
                tuple::owner(&ws, &to.to_string()),
            )
        }))
    }

    /// The teams (not deleted) made before `at` (Postgres text): the 5.2
    /// backfill's, made when every channel was in every sidebar.
    ///
    /// # Errors
    /// The database failed.
    pub async fn teams_made_before(&self, at: &str) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT id FROM directory.workspaces
             WHERE kind = 'team' AND deleted_at IS NULL AND created_at < $1::text::timestamptz
             ORDER BY id",
            at
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Every team (not deleted) whose sidebar lists joined channels, with
    /// its default channel: the 12.2 backfill's (each member gets a
    /// `channel_members` row in it).
    ///
    /// # Errors
    /// The database failed.
    pub async fn team_defaults(&self) -> Result<Vec<(Uuid, Uuid)>, Error> {
        let rows = sqlx::query!(
            r#"SELECT id, (settings ->> 'default_channel_id')::uuid AS "general!"
               FROM directory.workspaces
               WHERE kind = 'team' AND deleted_at IS NULL
                 AND coalesce(settings ->> 'channel_list', 'joined') = 'joined'
                 AND settings ->> 'default_channel_id' IS NOT NULL
               ORDER BY id"#
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.id, r.general)).collect())
    }
}
