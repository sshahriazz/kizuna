//! The role editor's facts (slice 10.1; docs/03 §5.3): making, changing
//! and ordering roles, who holds which, and every grant in force. Each
//! write is one transaction with its relationship changes in the outbox;
//! positions are an order kept here only (never a relationship).
//!
//! Who may do it (`manage_roles`, and the role-position rule) is the
//! caller's to check first, with [`crate::Authorizer`] and
//! [`Store::highest_position`].

use std::collections::HashMap;

use kizuna_contract_authz::{Capability, tuple};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{RoleRow, Store, future};
use crate::outbox::Change;
use crate::{Error, Who};

/// What an edit changes (`None`: left as it is).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoleEdit {
    pub name: Option<String>,
    /// `Some(None)` takes the colour away.
    pub color: Option<Option<i32>>,
    pub mentionable: Option<bool>,
    pub hoist: Option<bool>,
}

/// One grant in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrantRow {
    pub capability: Capability,
    pub who: Who,
    pub until_ms: Option<i64>,
}

/// A role someone holds, and until when (`None`: for good).
pub type Held = (Uuid, Option<i64>);

/// What [`Store::set_member_roles_in`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RolesSet {
    /// The roles they held before (not the base role).
    pub had: Vec<Uuid>,
    /// A role was given (or its end changed).
    pub added: bool,
    /// A role was taken away.
    pub removed: bool,
}

impl Store {
    /// The role `role` and its workspace.
    ///
    /// # Errors
    /// The database failed.
    pub async fn role(&self, role: Uuid) -> Result<Option<(Uuid, RoleRow)>, Error> {
        Ok(sqlx::query!(
            "SELECT workspace_id, id, name, color, position, is_base, hoist, mentionable
             FROM access.roles WHERE id = $1",
            role
        )
        .fetch_optional(&self.pool)
        .await?
        .map(|r| {
            (
                r.workspace_id,
                RoleRow {
                    id: r.id,
                    name: r.name,
                    color: r.color,
                    position: r.position,
                    is_base: r.is_base,
                    hoist: r.hoist,
                    mentionable: r.mentionable,
                },
            )
        }))
    }

    /// A new role just above the base role (every other role moves up
    /// one), held by nobody and allowed nothing. The workspace's roles are
    /// locked while it is placed.
    ///
    /// # Errors
    /// [`Error::Invalid`] when the workspace has `max` roles already.
    pub async fn add_role(
        &self,
        workspace: Uuid,
        name: &str,
        color: Option<i32>,
        hoist: bool,
        mentionable: bool,
        max: usize,
    ) -> Result<RoleRow, Error> {
        let mut tx = self.pool.begin().await?;
        let made =
            Self::add_role_in(&mut tx, workspace, name, color, hoist, mentionable, max).await?;
        tx.commit().await?;
        Ok(made)
    }

    /// [`Store::add_role`] in the caller's transaction (`tx`).
    ///
    /// # Errors
    /// As [`Store::add_role`].
    pub async fn add_role_in(
        tx: &mut PgConnection,
        workspace: Uuid,
        name: &str,
        color: Option<i32>,
        hoist: bool,
        mentionable: bool,
        max: usize,
    ) -> Result<RoleRow, Error> {
        let ids = sqlx::query_scalar!(
            "SELECT id FROM access.roles WHERE workspace_id = $1 FOR UPDATE",
            workspace
        )
        .fetch_all(&mut *tx)
        .await?;
        if ids.len() >= max {
            return Err(Error::Invalid(format!(
                "a workspace has at most {max} roles"
            )));
        }
        sqlx::query!(
            "UPDATE access.roles SET position = position + 1, updated_at = now()
             WHERE workspace_id = $1 AND NOT is_base",
            workspace
        )
        .execute(&mut *tx)
        .await?;
        let id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO access.roles (id, workspace_id, name, color, position, hoist, mentionable)
             VALUES ($1, $2, $3, $4, 1, $5, $6)",
            id,
            workspace,
            name,
            color,
            hoist,
            mentionable
        )
        .execute(&mut *tx)
        .await?;
        Ok(RoleRow {
            id,
            name: name.to_owned(),
            color,
            position: 1,
            is_base: false,
            hoist,
            mentionable,
        })
    }

    /// Changes what `edit` sets on `role` (not the base role: the caller
    /// refuses that). The role as it is now, and whether anything changed.
    ///
    /// # Errors
    /// [`Error::NotFound`] for a role that isn't the workspace's.
    pub async fn update_role(
        &self,
        workspace: Uuid,
        role: Uuid,
        edit: &RoleEdit,
    ) -> Result<(RoleRow, bool), Error> {
        let mut conn = self.pool.acquire().await?;
        let (now, was) = Self::update_role_in(&mut conn, workspace, role, edit).await?;
        let changed = now != was;
        Ok((now, changed))
    }

    /// [`Store::update_role`] in the caller's transaction (`conn`): the
    /// role as it is now, and as it was.
    ///
    /// # Errors
    /// As [`Store::update_role`].
    pub async fn update_role_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        role: Uuid,
        edit: &RoleEdit,
    ) -> Result<(RoleRow, RoleRow), Error> {
        let (clear, color) = match edit.color {
            Some(None) => (true, None),
            Some(Some(c)) => (false, Some(c)),
            None => (false, None),
        };
        let row = sqlx::query!(
            r#"WITH old AS (
                 SELECT name, color, hoist, mentionable FROM access.roles
                 WHERE id = $1 AND workspace_id = $2 FOR UPDATE
               )
               UPDATE access.roles r SET
                 name = coalesce($3, r.name),
                 color = CASE WHEN $4 THEN NULL ELSE coalesce($5, r.color) END,
                 mentionable = coalesce($6, r.mentionable),
                 hoist = coalesce($7, r.hoist),
                 updated_at = now()
               FROM old
               WHERE r.id = $1 AND r.workspace_id = $2
               RETURNING r.id, r.name, r.color, r.position, r.is_base, r.hoist, r.mentionable,
                 old.name AS old_name, old.color AS old_color, old.hoist AS old_hoist,
                 old.mentionable AS old_mentionable"#,
            role,
            workspace,
            edit.name.as_deref(),
            clear,
            color,
            edit.mentionable,
            edit.hoist
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NotFound("role"))?;
        Ok((
            RoleRow {
                id: row.id,
                name: row.name,
                color: row.color,
                position: row.position,
                is_base: row.is_base,
                hoist: row.hoist,
                mentionable: row.mentionable,
            },
            RoleRow {
                id: row.id,
                name: row.old_name,
                color: row.old_color,
                position: row.position,
                is_base: row.is_base,
                hoist: row.old_hoist,
                mentionable: row.old_mentionable,
            },
        ))
    }

    /// Puts every role but the base role in `order` (most senior first):
    /// positions become `order.len()` down to 1. The roles that moved.
    ///
    /// # Errors
    /// [`Error::Invalid`] unless `order` names each of them once.
    pub async fn reorder_roles(
        &self,
        workspace: Uuid,
        order: &[Uuid],
    ) -> Result<Vec<RoleRow>, Error> {
        let mut tx = self.pool.begin().await?;
        let (moved, _) = Self::reorder_roles_in(&mut tx, workspace, order).await?;
        tx.commit().await?;
        Ok(moved)
    }

    /// [`Store::reorder_roles`] in the caller's transaction (`tx`): the
    /// roles that moved, and every role but the base role as it was, most
    /// senior first.
    ///
    /// # Errors
    /// As [`Store::reorder_roles`].
    pub async fn reorder_roles_in(
        tx: &mut PgConnection,
        workspace: Uuid,
        order: &[Uuid],
    ) -> Result<(Vec<RoleRow>, Vec<RoleRow>), Error> {
        let was = sqlx::query_as!(
            RoleRow,
            "SELECT id, name, color, position, is_base, hoist, mentionable FROM access.roles
             WHERE workspace_id = $1 AND NOT is_base ORDER BY position DESC FOR UPDATE",
            workspace
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut there: Vec<Uuid> = was.iter().map(|r| r.id).collect();
        let mut asked = order.to_vec();
        there.sort_unstable();
        asked.sort_unstable();
        if there != asked {
            return Err(Error::Invalid(
                "name every role but the base role, once each".into(),
            ));
        }
        let n = i32::try_from(order.len()).map_err(|_| Error::Invalid("too many roles".into()))?;
        let positions: Vec<i32> = (1..=n).rev().collect();
        let moved = sqlx::query_as!(
            RoleRow,
            "UPDATE access.roles r SET position = u.position, updated_at = now()
             FROM UNNEST($2::uuid[], $3::int4[]) AS u(id, position)
             WHERE r.id = u.id AND r.workspace_id = $1 AND r.position <> u.position
             RETURNING r.id, r.name, r.color, r.position, r.is_base, r.hoist, r.mentionable",
            workspace,
            order,
            &positions
        )
        .fetch_all(&mut *tx)
        .await?;
        Ok((moved, was))
    }

    /// How many hold each role of `workspace` now (the base role isn't
    /// stored per person: its count is the workspace's members). One
    /// grouped read on the primary key's workspace prefix; a count isn't
    /// stored, since roles held for a while end without a write.
    ///
    /// # Errors
    /// The database failed.
    pub async fn role_counts(&self, workspace: Uuid) -> Result<HashMap<Uuid, i64>, Error> {
        Ok(sqlx::query!(
            r#"SELECT role_id, count(*) AS "n!" FROM access.member_roles
               WHERE workspace_id = $1 AND (until IS NULL OR until > now())
               GROUP BY role_id"#,
            workspace
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| (r.role_id, r.n))
        .collect())
    }

    /// Every grant of `workspace` in force (not ended), by capability.
    ///
    /// # Errors
    /// The database failed.
    pub async fn grants(&self, workspace: Uuid) -> Result<Vec<GrantRow>, Error> {
        let rows = sqlx::query!(
            r#"SELECT capability, subject_kind, subject_id,
                      (extract(epoch FROM until) * 1000)::int8 AS until_ms
               FROM access.workspace_grants
               WHERE workspace_id = $1 AND (until IS NULL OR until > now())
               ORDER BY capability, subject_kind, subject_id"#,
            workspace
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| {
                Some(GrantRow {
                    capability: Capability::from_name(&r.capability)?,
                    who: if r.subject_kind == 0 {
                        Who::Role(r.subject_id)
                    } else {
                        Who::Person(r.subject_id)
                    },
                    until_ms: r.until_ms,
                })
            })
            .collect())
    }

    /// The roles `principal` holds in `workspace` now (besides the base
    /// role), most senior first, with their ends.
    ///
    /// # Errors
    /// The database failed.
    pub async fn held(&self, workspace: Uuid, principal: Uuid) -> Result<Vec<Held>, Error> {
        Ok(sqlx::query!(
            r#"SELECT m.role_id, (extract(epoch FROM m.until) * 1000)::int8 AS until_ms
               FROM access.member_roles m JOIN access.roles r ON r.id = m.role_id
               WHERE m.workspace_id = $1 AND m.principal_id = $2
                 AND (m.until IS NULL OR m.until > now())
               ORDER BY r.position DESC, r.id"#,
            workspace,
            principal
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| (r.role_id, r.until_ms))
        .collect())
    }

    /// `principal` holds exactly `wanted` there besides the base role:
    /// roles not named are taken away, new ones (or new ends) written, in
    /// one transaction with their relationships. Whether a role was added
    /// (or its end changed), and whether one was taken away.
    ///
    /// # Errors
    /// [`Error::NotFound`] for a role not of the workspace;
    /// [`Error::Invalid`] for the base role or an end in the past.
    pub async fn set_member_roles(
        &self,
        workspace: Uuid,
        principal: Uuid,
        wanted: &[Held],
        by: Uuid,
    ) -> Result<(bool, bool), Error> {
        let mut tx = self.pool.begin().await?;
        let (set, changes) =
            Self::set_member_roles_in(&mut tx, workspace, principal, wanted, by).await?;
        self.finish(tx, workspace, &changes).await?;
        Ok((set.added, set.removed))
    }

    /// [`Store::set_member_roles`] in the caller's transaction (`tx`),
    /// with the relationship changes for its outbox.
    ///
    /// # Errors
    /// As [`Store::set_member_roles`].
    pub async fn set_member_roles_in(
        tx: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
        wanted: &[Held],
        by: Uuid,
    ) -> Result<(RolesSet, Vec<Change>), Error> {
        for (_, until) in wanted {
            future(*until)?;
        }
        let ids: Vec<Uuid> = wanted.iter().map(|(r, _)| *r).collect();
        let known = sqlx::query!(
            "SELECT id, is_base FROM access.roles WHERE workspace_id = $1 AND id = ANY($2)",
            workspace,
            &ids
        )
        .fetch_all(&mut *tx)
        .await?;
        if known.len() != ids.len() {
            return Err(Error::NotFound("role"));
        }
        if known.iter().any(|r| r.is_base) {
            return Err(Error::Invalid("every member holds the base role".into()));
        }
        let had: HashMap<Uuid, Option<i64>> = sqlx::query!(
            r#"SELECT role_id, (extract(epoch FROM until) * 1000)::int8 AS until_ms
               FROM access.member_roles WHERE workspace_id = $1 AND principal_id = $2
               FOR UPDATE"#,
            workspace,
            principal
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|r| (r.role_id, r.until_ms))
        .collect();
        let p = principal.to_string();
        let mut changes = Vec::new();
        let gone: Vec<Uuid> = had.keys().filter(|r| !ids.contains(r)).copied().collect();
        if !gone.is_empty() {
            sqlx::query!(
                "DELETE FROM access.member_roles
                 WHERE workspace_id = $1 AND principal_id = $2 AND role_id = ANY($3)",
                workspace,
                principal,
                &gone
            )
            .execute(&mut *tx)
            .await?;
            changes.extend(
                gone.iter()
                    .map(|r| Change::delete(tuple::role_member(&r.to_string(), &p))),
            );
        }
        let mut added = false;
        for &(role, until) in wanted {
            if had.get(&role) == Some(&until) {
                continue;
            }
            sqlx::query!(
                "INSERT INTO access.member_roles (workspace_id, principal_id, role_id, until, granted_by)
                 VALUES ($1, $2, $3, CASE WHEN $4::bigint IS NULL THEN NULL ELSE to_timestamp($4 / 1000.0) END, $5)
                 ON CONFLICT (workspace_id, principal_id, role_id) DO UPDATE
                   SET until = EXCLUDED.until, granted_by = EXCLUDED.granted_by, granted_at = now()",
                workspace,
                principal,
                role,
                until,
                by
            )
            .execute(&mut *tx)
            .await?;
            changes.push(Change::touch(
                tuple::role_member(&role.to_string(), &p).until(until),
            ));
            added = true;
        }
        let removed = !gone.is_empty();
        let mut had: Vec<Uuid> = had.into_keys().collect();
        had.sort_unstable();
        Ok((
            RolesSet {
                had,
                added,
                removed,
            },
            changes,
        ))
    }
}
