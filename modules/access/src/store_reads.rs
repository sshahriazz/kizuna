//! Roles as members read them (slice 7.4; docs/03 §5.3): a workspace's
//! roles (the `@` picker, later Settings → Roles), who holds which (the
//! member list and picker), who holds a capability (the member list's
//! filter: Transfer ownership's finder), and which roles a message may
//! mention (decided by the app with the channel's `mention_everyone`).

use std::collections::{HashMap, HashSet};

use kizuna_contract_authz::Capability;
use uuid::Uuid;

use super::{Held, Store};
use crate::Error;

/// A role of the workspace, as a mention sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MentionRole {
    pub id: Uuid,
    /// Anyone who may post may ping it: mentionable and not the base role
    /// (the base role is everyone: it needs `mention_everyone`, as
    /// `@channel` does).
    pub free: bool,
}

/// A role as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRow {
    pub id: Uuid,
    pub name: String,
    /// `0xRRGGBB`.
    pub color: Option<i32>,
    pub position: i32,
    pub is_base: bool,
    pub hoist: bool,
    pub mentionable: bool,
}

/// Who holds a capability in a workspace now, by its grants (besides
/// its owner, who holds every one: directory's fact, the caller's to
/// add): as the schema's permission reads it, `grant & active_member -
/// timed_out`, active membership left to the caller (who lists members).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holders {
    /// The base role is granted it: every member.
    pub everyone: bool,
    /// Granted it directly, or through a role they hold now.
    pub people: HashSet<Uuid>,
    /// Timed out now: they hold no capability until it ends.
    pub timed_out: HashSet<Uuid>,
}

impl Holders {
    /// Whether member `who` (not the owner) holds it.
    #[must_use]
    pub fn holds(&self, who: Uuid) -> bool {
        (self.everyone || self.people.contains(&who)) && !self.timed_out.contains(&who)
    }
}

impl Store {
    /// Who holds `capability` in `workspace` now by its grants in force:
    /// people granted it, holders (not ended) of a role granted it, or
    /// everyone when the base role is; less those timed out. One query
    /// (the grants' primary key, `member_roles_by_role`, the timeouts'
    /// key); the owner is the caller's.
    ///
    /// # Errors
    /// The database failed.
    pub async fn holders(&self, workspace: Uuid, capability: Capability) -> Result<Holders, Error> {
        let rows = sqlx::query!(
            r#"WITH g AS (
                 SELECT subject_kind, subject_id FROM access.workspace_grants
                 WHERE workspace_id = $1 AND capability = $2
                   AND (until IS NULL OR until > now())
               )
               SELECT 0::int2 AS "kind!", NULL::uuid AS who
               FROM g JOIN access.roles r ON r.id = g.subject_id
               WHERE g.subject_kind = 0 AND r.is_base AND r.workspace_id = $1
               UNION ALL
               SELECT 1::int2, g.subject_id FROM g WHERE g.subject_kind = 1
               UNION ALL
               SELECT 1::int2, m.principal_id
               FROM g JOIN access.member_roles m ON m.role_id = g.subject_id
               WHERE g.subject_kind = 0 AND m.workspace_id = $1
                 AND (m.until IS NULL OR m.until > now())
               UNION ALL
               SELECT 2::int2, principal_id FROM access.timeouts
               WHERE workspace_id = $1 AND during @> now()"#,
            workspace,
            capability.name()
        )
        .fetch_all(&self.pool)
        .await?;
        let mut holders = Holders::default();
        for r in rows {
            match (r.kind, r.who) {
                (0, _) => holders.everyone = true,
                (1, Some(who)) => {
                    holders.people.insert(who);
                }
                (2, Some(who)) => {
                    holders.timed_out.insert(who);
                }
                _ => {}
            }
        }
        Ok(holders)
    }

    /// `workspace`'s roles, most senior first (the base role, at 0,
    /// last); ties by id. One query on `roles_by_ws`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn roles(&self, workspace: Uuid) -> Result<Vec<RoleRow>, Error> {
        Ok(sqlx::query_as!(
            RoleRow,
            "SELECT id, name, color, position, is_base, hoist, mentionable
             FROM access.roles WHERE workspace_id = $1
             ORDER BY position DESC, id",
            workspace
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Every role `principal` holds now in any of `workspaces`, the base
    /// roles (everyone's) included: what a role mention reaches (unread,
    /// slice 8.3: role mentions are counted on read). One query.
    ///
    /// # Errors
    /// The database failed.
    pub async fn roles_of(&self, principal: Uuid, workspaces: &[Uuid]) -> Result<Vec<Uuid>, Error> {
        if workspaces.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_scalar!(
            r#"SELECT id AS "id!" FROM access.roles WHERE workspace_id = ANY($2) AND is_base
               UNION
               SELECT role_id FROM access.member_roles
               WHERE principal_id = $1 AND workspace_id = ANY($2)
                 AND (until IS NULL OR until > now())"#,
            principal,
            workspaces
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// The member list's groups (4.3): for each member of `workspace` who
    /// holds a hoisted role now, the most senior one, with its position.
    /// Members without one aren't listed. One query on the primary key's
    /// workspace prefix.
    ///
    /// # Errors
    /// The database failed.
    pub async fn hoisted_roles(
        &self,
        workspace: Uuid,
    ) -> Result<HashMap<Uuid, (Uuid, i32)>, Error> {
        let rows = sqlx::query!(
            "SELECT DISTINCT ON (m.principal_id) m.principal_id, m.role_id, r.position
             FROM access.member_roles m JOIN access.roles r ON r.id = m.role_id
             WHERE m.workspace_id = $1 AND r.hoist AND NOT r.is_base
               AND (m.until IS NULL OR m.until > now())
             ORDER BY m.principal_id, r.position DESC, r.id",
            workspace
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.principal_id, (r.role_id, r.position)))
            .collect())
    }

    /// The roles each of `people` holds in `workspace` now (not expired),
    /// most senior first, each with its end (O8: a role editor sends the
    /// ends back); the base role, which everyone holds, isn't stored per
    /// person. One query on the primary key.
    ///
    /// # Errors
    /// The database failed.
    pub async fn held_roles(
        &self,
        workspace: Uuid,
        people: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<Held>>, Error> {
        if people.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            r#"SELECT m.principal_id, m.role_id,
                      (extract(epoch FROM m.until) * 1000)::int8 AS until_ms
               FROM access.member_roles m JOIN access.roles r ON r.id = m.role_id
               WHERE m.workspace_id = $1 AND m.principal_id = ANY($2)
                 AND (m.until IS NULL OR m.until > now())
               ORDER BY r.position DESC, r.id"#,
            workspace,
            people
        )
        .fetch_all(&self.pool)
        .await?;
        let mut held: HashMap<Uuid, Vec<Held>> = HashMap::new();
        for r in rows {
            held.entry(r.principal_id)
                .or_default()
                .push((r.role_id, r.until_ms));
        }
        Ok(held)
    }

    /// Which of `roles` are roles of `workspace`, and whether each may be
    /// pinged by anyone who posts. One query on the primary key; the rest
    /// (another workspace's, deleted, unknown) are left out.
    ///
    /// # Errors
    /// The database failed.
    pub async fn mention_roles(
        &self,
        workspace: Uuid,
        roles: &[Uuid],
    ) -> Result<Vec<MentionRole>, Error> {
        if roles.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query!(
            r#"SELECT id, (mentionable AND NOT is_base) AS "free!"
               FROM access.roles
               WHERE id = ANY($1) AND workspace_id = $2"#,
            roles,
            workspace
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| MentionRole {
            id: r.id,
            free: r.free,
        })
        .collect())
    }
}
