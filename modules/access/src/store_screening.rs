//! Rules screening's facts (slice 10.6; docs/03 §5.3): a workspace's
//! setting, and who was asked to agree to its rules and when they did. A
//! newcomer still waiting is the `awaiting_rules` relationship: they can
//! look and read; posting and reacting wait until they agree. Who may
//! change the setting is the caller's to check first.

use std::collections::HashMap;

use kizuna_contract_authz::tuple;
use sqlx::PgConnection;
use uuid::Uuid;

use super::Store;
use crate::Error;
use crate::outbox::Change;

/// A workspace's rules screening as stored (no row: its kind's default).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreeningRow {
    pub enabled: bool,
    /// The channel with the rules; `None`: the channel named "rules".
    pub rules_channel: Option<Uuid>,
}

/// Someone asked to agree: when they did (`None`: not yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Agreement {
    pub asked_at_ms: i64,
    pub agreed_at_ms: Option<i64>,
}

impl Agreement {
    /// Still waiting to agree.
    #[must_use]
    pub const fn waiting(&self) -> bool {
        self.agreed_at_ms.is_none()
    }
}

fn relationship(workspace: Uuid, principal: Uuid) -> tuple::Tuple {
    tuple::awaiting_rules(&workspace.to_string(), &principal.to_string())
}

impl Store {
    /// `workspace`'s rules screening, if set.
    ///
    /// # Errors
    /// The database failed.
    pub async fn screening(&self, workspace: Uuid) -> Result<Option<ScreeningRow>, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::screening_in(&mut conn, workspace).await
    }

    /// [`Store::screening`] on the caller's connection (a join reads it in
    /// its transaction).
    ///
    /// # Errors
    /// The database failed.
    pub async fn screening_in(
        conn: &mut PgConnection,
        workspace: Uuid,
    ) -> Result<Option<ScreeningRow>, Error> {
        Ok(sqlx::query!(
            "SELECT enabled, rules_channel_id FROM access.rules_screening WHERE workspace_id = $1",
            workspace
        )
        .fetch_optional(conn)
        .await?
        .map(|r| ScreeningRow {
            enabled: r.enabled,
            rules_channel: r.rules_channel_id,
        }))
    }

    /// The workspaces whose admins turned screening off (Discover, 4.8,
    /// lists only communities that screen; a community with no row
    /// screens).
    ///
    /// # Errors
    /// The database failed.
    pub async fn screening_off(&self) -> Result<Vec<Uuid>, Error> {
        Ok(
            sqlx::query_scalar!(
                "SELECT workspace_id FROM access.rules_screening WHERE NOT enabled"
            )
            .fetch_all(&self.pool)
            .await?,
        )
    }

    /// Sets `workspace`'s rules screening, in the caller's transaction:
    /// what it was (if set), and, turned off, those still waiting (let in:
    /// their rows and relationships go).
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_screening_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        now: ScreeningRow,
        by: Uuid,
    ) -> Result<(Option<ScreeningRow>, Vec<Uuid>, Vec<Change>), Error> {
        let was = sqlx::query!(
            "SELECT enabled, rules_channel_id FROM access.rules_screening
             WHERE workspace_id = $1 FOR UPDATE",
            workspace
        )
        .fetch_optional(&mut *conn)
        .await?
        .map(|r| ScreeningRow {
            enabled: r.enabled,
            rules_channel: r.rules_channel_id,
        });
        sqlx::query!(
            "INSERT INTO access.rules_screening (workspace_id, enabled, rules_channel_id, updated_by)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (workspace_id) DO UPDATE
               SET enabled = EXCLUDED.enabled, rules_channel_id = EXCLUDED.rules_channel_id,
                   updated_by = EXCLUDED.updated_by, updated_at = now()",
            workspace,
            now.enabled,
            now.rules_channel,
            by
        )
        .execute(&mut *conn)
        .await?;
        let let_in = if now.enabled {
            Vec::new()
        } else {
            sqlx::query_scalar!(
                "DELETE FROM access.rules_agreements
                 WHERE workspace_id = $1 AND agreed_at IS NULL
                 RETURNING principal_id",
                workspace
            )
            .fetch_all(&mut *conn)
            .await?
        };
        let changes = let_in
            .iter()
            .map(|p| Change::delete(relationship(workspace, *p)))
            .collect();
        Ok((was, let_in, changes))
    }

    /// Asks `principal`, joining `workspace`, to agree to its rules, in the
    /// join's transaction (joining again asks again).
    ///
    /// # Errors
    /// The database failed.
    pub async fn ask_to_agree_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<Change, Error> {
        sqlx::query!(
            "INSERT INTO access.rules_agreements (workspace_id, principal_id)
             VALUES ($1, $2)
             ON CONFLICT (workspace_id, principal_id) DO UPDATE
               SET asked_at = now(), agreed_at = NULL",
            workspace,
            principal
        )
        .execute(conn)
        .await?;
        Ok(Change::touch(relationship(workspace, principal)))
    }

    /// `principal` agrees to `workspace`'s rules, in the caller's
    /// transaction: when (Unix ms) and the change; `None` when they
    /// weren't waiting (agreed already, or never asked).
    ///
    /// # Errors
    /// The database failed.
    pub async fn agree_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<Option<(i64, Change)>, Error> {
        let at = sqlx::query_scalar!(
            r#"UPDATE access.rules_agreements SET agreed_at = now()
               WHERE workspace_id = $1 AND principal_id = $2 AND agreed_at IS NULL
               RETURNING (extract(epoch FROM agreed_at) * 1000)::int8 AS "at!""#,
            workspace,
            principal
        )
        .fetch_optional(conn)
        .await?;
        Ok(at.map(|at| (at, Change::delete(relationship(workspace, principal)))))
    }

    /// Whether `principal` was asked to agree in `workspace`, and when
    /// they did.
    ///
    /// # Errors
    /// The database failed.
    pub async fn agreement(
        &self,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<Option<Agreement>, Error> {
        Ok(self
            .agreements(workspace, &[principal])
            .await?
            .remove(&principal))
    }

    /// [`Store::agreement`] for each of `people` asked.
    ///
    /// # Errors
    /// The database failed.
    pub async fn agreements(
        &self,
        workspace: Uuid,
        people: &[Uuid],
    ) -> Result<HashMap<Uuid, Agreement>, Error> {
        Ok(sqlx::query!(
            r#"SELECT principal_id,
                      (extract(epoch FROM asked_at) * 1000)::int8 AS "asked_at_ms!",
                      (extract(epoch FROM agreed_at) * 1000)::int8 AS agreed_at_ms
               FROM access.rules_agreements
               WHERE workspace_id = $1 AND principal_id = ANY($2)"#,
            workspace,
            people
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| {
            (
                r.principal_id,
                Agreement {
                    asked_at_ms: r.asked_at_ms,
                    agreed_at_ms: r.agreed_at_ms,
                },
            )
        })
        .collect())
    }

    /// The workspaces where `principal` still has to agree to the rules.
    ///
    /// # Errors
    /// The database failed.
    pub async fn awaiting_rules(&self, principal: Uuid) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT workspace_id FROM access.rules_agreements
             WHERE principal_id = $1 AND agreed_at IS NULL",
            principal
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// `principal`'s agreement in `workspace` goes (they left), in the
    /// caller's transaction: the relationship too if they were waiting.
    pub(super) async fn forget_agreement(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<Option<Change>, Error> {
        let waiting = sqlx::query_scalar!(
            r#"DELETE FROM access.rules_agreements WHERE workspace_id = $1 AND principal_id = $2
               RETURNING agreed_at IS NULL AS "waiting!""#,
            workspace,
            principal
        )
        .fetch_optional(conn)
        .await?;
        Ok(waiting
            .filter(|w| *w)
            .map(|_| Change::delete(relationship(workspace, principal))))
    }
}
