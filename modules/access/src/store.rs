//! Changing who can do what (docs/03 §5.3). Every change is one Postgres
//! transaction that updates its rows and writes the matching relationship
//! changes to the outbox ([`crate::outbox`]); after it commits, revocations
//! apply here at once and the relay wakes.
//!
//! Queries are checked against the schema at compile time (`sqlx::query!`,
//! metadata in `.sqlx/`). Times cross the wire as Unix milliseconds.
//!
//! Who may make a change (the capability, and the role-position rule:
//! nobody acts on a role or person at or above their own highest role) is
//! the caller's to check, with [`crate::Authorizer`] and
//! [`Store::highest_position`].

use std::collections::HashSet;
use std::sync::Arc;

use kizuna_contract_authz::tuple;
use kizuna_contract_authz::{Capability, Rule};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::live::Live;
use crate::outbox::{self, Change};
use crate::{Error, Who, now_ms};

#[path = "store_access.rs"]
mod access_list;
#[path = "store_backfills.rs"]
mod backfills;
#[path = "store_dsr.rs"]
mod dsr;
pub use access_list::{AccessEntry, MuteRow};
#[path = "store_channels.rs"]
mod channels;
pub use channels::Level;
#[path = "store_moderation.rs"]
mod moderation;
pub use moderation::{AutomodRow, BanRow, TimeoutRow};
#[path = "store_held.rs"]
mod held;
pub use held::HeldRow;
#[path = "store_reads.rs"]
mod reads;
pub use reads::{Holders, MentionRole, RoleRow};
#[path = "store_roles.rs"]
mod roles;
pub use roles::{GrantRow, Held, RoleEdit, RolesSet};
#[path = "store_screening.rs"]
mod screening;
pub use screening::{Agreement, ScreeningRow};

/// A new role (not the base role).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRole {
    pub name: String,
    /// `0xRRGGBB`.
    pub color: Option<i32>,
    /// Higher is more senior; at least 1 (the base role is 0).
    pub position: i32,
    pub hoist: bool,
    pub mentionable: bool,
}

/// Relationships kept by other modules (directory's owners and members,
/// conversation's channels, threads and DM participants), written through
/// [`Store::write_facts`] or [`outbox::record`] in their own transactions.
pub const EXTERNAL: [(&str, &str); 5] = [
    (tuple::WORKSPACE, "owner"),
    (tuple::WORKSPACE, "member"),
    (tuple::CHANNEL, "workspace"),
    (tuple::CHANNEL, "parent"),
    (tuple::CHANNEL, "participant"),
];

/// Which template a new workspace starts from (the app passes its kind;
/// access knows nothing of directory). It picks the base role's grants
/// (docs/design/workspace-kinds.md §3, §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    /// Slack-shaped: every member may invite, create channels, pin and
    /// mention everyone.
    Team,
    /// Discord-shaped: members may invite; Admins make the structure.
    Community,
}

/// Who may post in a template channel besides its managers (everyone
/// there may see it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posters {
    /// Every member (the base role).
    Everyone,
    /// Moderators and Admins (#announcements).
    Moderators,
    /// Admins only (#rules).
    Admins,
    /// Only Moderators and Admins see and post: private (#moderators, 5.2).
    ModeratorsOnly,
}

/// A role every new workspace starts with ([`Store::new_workspace`]).
struct DefaultRole {
    name: &'static str,
    color: Option<i32>,
    position: i32,
    hoist: bool,
    mentionable: bool,
    caps: &'static [Capability],
}

/// What a team's base role may do (owner decision Q2, and §5: members
/// create channels).
const TEAM_MEMBER: &[Capability] = &[
    Capability::ManageInvites,
    Capability::CreateChannels,
    Capability::PinMessages,
    Capability::MentionEveryone,
];

/// The name of slice 5.1's backfill in `access.backfills`.
const BACKFILL_5_1: &str = "5.1-create-channels";

/// What a community's base role may do.
const COMMUNITY_MEMBER: &[Capability] = &[Capability::ManageInvites];

/// Member (the base role: everyone; what it may do follows the template),
/// Moderator, Admin (every capability), in position order.
const fn default_roles(template: Template) -> [DefaultRole; 3] {
    [
        DefaultRole {
            name: "Member",
            color: None,
            position: 0,
            hoist: false,
            mentionable: false,
            caps: match template {
                Template::Team => TEAM_MEMBER,
                Template::Community => COMMUNITY_MEMBER,
            },
        },
        DefaultRole {
            name: "Moderator",
            color: Some(0x0030_A46C),
            position: 1,
            hoist: true,
            mentionable: true,
            caps: &[
                Capability::ManageMessages,
                Capability::PinMessages,
                Capability::KickMembers,
                Capability::BanMembers,
                Capability::TimeoutMembers,
                Capability::ViewAuditLog,
            ],
        },
        DefaultRole {
            name: "Admin",
            color: Some(0x00E5_484D),
            position: 2,
            hoist: true,
            mentionable: false,
            caps: &Capability::ALL,
        },
    ]
}

/// One channel access entry, in the caller's transaction.
async fn insert_access(
    conn: &mut PgConnection,
    workspace: Uuid,
    channel: Uuid,
    rule: Rule,
    who: Who,
    by: Uuid,
) -> Result<Change, Error> {
    sqlx::query!(
        "INSERT INTO access.channel_access
           (channel_id, workspace_id, rule, subject_kind, subject_id, granted_by)
         VALUES ($1, $2, $3, $4, $5, $6)",
        channel,
        workspace,
        rule.name(),
        who.kind(),
        who.id(),
        by
    )
    .execute(&mut *conn)
    .await?;
    Ok(Change::touch(tuple::access(
        &channel.to_string(),
        rule,
        &who.subject(),
    )))
}

#[derive(Clone)]
pub struct Store {
    pool: PgPool,
    live: Arc<Live>,
}

fn future(until_ms: Option<i64>) -> Result<(), Error> {
    match until_ms {
        Some(u) if u <= now_ms() => Err(Error::Invalid("that end has already passed".into())),
        _ => Ok(()),
    }
}

fn reason(reason: Option<&str>) -> Result<(), Error> {
    match reason {
        Some(r) if r.chars().count() > 512 => {
            Err(Error::Invalid("a reason is at most 512 characters".into()))
        }
        _ => Ok(()),
    }
}

impl Store {
    pub(crate) fn new(pool: PgPool, live: Arc<Live>) -> Self {
        Self { pool, live }
    }

    async fn finish(
        &self,
        mut tx: Transaction<'_, Postgres>,
        aggregate: Uuid,
        changes: &[Change],
    ) -> Result<(), Error> {
        if changes.is_empty() {
            tx.commit().await?;
            return Ok(());
        }
        let pending = outbox::record(&mut tx, aggregate, changes).await?;
        tx.commit().await?;
        self.live.committed(&pending);
        Ok(())
    }

    /// Checks `role` is one of `workspace`'s; returns whether it's the base role.
    async fn role_in(conn: &mut PgConnection, workspace: Uuid, role: Uuid) -> Result<bool, Error> {
        sqlx::query_scalar!(
            "SELECT is_base FROM access.roles WHERE id = $1 AND workspace_id = $2",
            role,
            workspace
        )
        .fetch_optional(conn)
        .await?
        .ok_or(Error::NotFound("role"))
    }

    async fn subject_in(conn: &mut PgConnection, workspace: Uuid, who: Who) -> Result<(), Error> {
        if let Who::Role(role) = who {
            Self::role_in(conn, workspace, role).await?;
        }
        Ok(())
    }

    // ── Roles ─────────────────────────────────────────────────────────────

    /// The workspace's base role ("Member", held by every member), made on
    /// first use.
    ///
    /// # Errors
    /// The database failed.
    pub async fn base_role(&self, workspace: Uuid) -> Result<Uuid, Error> {
        let mut tx = self.pool.begin().await?;
        let id = Uuid::now_v7();
        let made = sqlx::query_scalar!(
            "INSERT INTO access.roles (id, workspace_id, name, position, is_base)
             VALUES ($1, $2, 'Member', 0, true)
             ON CONFLICT (workspace_id) WHERE is_base DO NOTHING
             RETURNING id",
            id,
            workspace
        )
        .fetch_optional(&mut *tx)
        .await?;
        if made.is_none() {
            let existing = sqlx::query_scalar!(
                "SELECT id FROM access.roles WHERE workspace_id = $1 AND is_base",
                workspace
            )
            .fetch_one(&mut *tx)
            .await?;
            tx.commit().await?;
            return Ok(existing);
        }
        let ws = workspace.to_string();
        let changes = [Change::touch(tuple::base_role(&id.to_string(), &ws))];
        self.finish(tx, workspace, &changes).await?;
        Ok(id)
    }

    /// A new role, held by nobody and allowed nothing yet.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad name, colour or position.
    pub async fn create_role(&self, workspace: Uuid, role: &NewRole) -> Result<Uuid, Error> {
        let name = role.name.trim();
        if name.is_empty() || name.chars().count() > 64 {
            return Err(Error::Invalid("a role name is 1 to 64 characters".into()));
        }
        if role.position < 1 {
            return Err(Error::Invalid("only the base role is at position 0".into()));
        }
        if role.color.is_some_and(|c| !(0..=0x00FF_FFFF).contains(&c)) {
            return Err(Error::Invalid("a colour is 0xRRGGBB".into()));
        }
        let id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO access.roles (id, workspace_id, name, color, position, hoist, mentionable)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
            id,
            workspace,
            name,
            role.color,
            role.position,
            role.hoist,
            role.mentionable
        )
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Deletes a role with everything that names it: who holds it, what it
    /// may do, the channels it's on.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Invalid`] for the base role.
    pub async fn delete_role(&self, workspace: Uuid, role: Uuid) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let changes = Self::delete_role_in(&mut tx, workspace, role).await?;
        self.finish(tx, workspace, &changes).await
    }

    /// [`Store::delete_role`] in the caller's transaction (`tx`), with the
    /// relationship changes for its outbox.
    ///
    /// # Errors
    /// As [`Store::delete_role`].
    pub async fn delete_role_in(
        tx: &mut PgConnection,
        workspace: Uuid,
        role: Uuid,
    ) -> Result<Vec<Change>, Error> {
        if Self::role_in(&mut *tx, workspace, role).await? {
            return Err(Error::Invalid("the base role can't be deleted".into()));
        }
        let (ws, r) = (workspace.to_string(), role.to_string());
        let group = tuple::Subject::Role(r.clone());
        let mut changes = Vec::new();
        for p in sqlx::query_scalar!(
            "DELETE FROM access.member_roles WHERE role_id = $1 RETURNING principal_id",
            role
        )
        .fetch_all(&mut *tx)
        .await?
        {
            changes.push(Change::delete(tuple::role_member(&r, &p.to_string())));
        }
        changes
            .extend(Self::drop_subject(&mut *tx, workspace, &ws, Who::Role(role), &group).await?);
        sqlx::query!("DELETE FROM access.roles WHERE id = $1", role)
            .execute(&mut *tx)
            .await?;
        Ok(changes)
    }

    /// Removes every grant and channel access entry of `who` there.
    async fn drop_subject(
        tx: &mut PgConnection,
        workspace: Uuid,
        ws: &str,
        who: Who,
        subject: &tuple::Subject,
    ) -> Result<Vec<Change>, Error> {
        let mut changes = Vec::new();
        for cap in sqlx::query_scalar!(
            "DELETE FROM access.workspace_grants
             WHERE workspace_id = $1 AND subject_kind = $2 AND subject_id = $3
             RETURNING capability",
            workspace,
            who.kind(),
            who.id()
        )
        .fetch_all(&mut *tx)
        .await?
        {
            if let Some(cap) = Capability::from_name(&cap) {
                changes.push(Change::delete(tuple::grant(ws, cap, subject)));
            }
        }
        for row in sqlx::query!(
            "DELETE FROM access.channel_access
             WHERE workspace_id = $1 AND subject_kind = $2 AND subject_id = $3
             RETURNING channel_id, rule",
            workspace,
            who.kind(),
            who.id()
        )
        .fetch_all(&mut *tx)
        .await?
        {
            if let Some(rule) = Rule::from_name(&row.rule) {
                changes.push(Change::delete(tuple::access(
                    &row.channel_id.to_string(),
                    rule,
                    subject,
                )));
            }
        }
        Ok(changes)
    }

    /// `principal` holds `role` (for good, or until `until_ms`).
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Invalid`] for the base role (everyone
    /// holds it) or an end in the past.
    pub async fn assign_role(
        &self,
        workspace: Uuid,
        principal: Uuid,
        role: Uuid,
        until_ms: Option<i64>,
        by: Option<Uuid>,
    ) -> Result<(), Error> {
        future(until_ms)?;
        let mut tx = self.pool.begin().await?;
        if Self::role_in(&mut tx, workspace, role).await? {
            return Err(Error::Invalid("every member holds the base role".into()));
        }
        sqlx::query!(
            "INSERT INTO access.member_roles (workspace_id, principal_id, role_id, until, granted_by)
             VALUES ($1, $2, $3, CASE WHEN $4::bigint IS NULL THEN NULL ELSE to_timestamp($4 / 1000.0) END, $5)
             ON CONFLICT (workspace_id, principal_id, role_id) DO UPDATE
               SET until = EXCLUDED.until, granted_by = EXCLUDED.granted_by, granted_at = now()",
            workspace,
            principal,
            role,
            until_ms,
            by
        )
        .execute(&mut *tx)
        .await?;
        let t = tuple::role_member(&role.to_string(), &principal.to_string()).until(until_ms);
        self.finish(tx, workspace, &[Change::touch(t)]).await
    }

    /// `principal` no longer holds `role`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn unassign_role(
        &self,
        workspace: Uuid,
        principal: Uuid,
        role: Uuid,
    ) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let gone = sqlx::query!(
            "DELETE FROM access.member_roles
             WHERE workspace_id = $1 AND principal_id = $2 AND role_id = $3",
            workspace,
            principal,
            role
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let changes: Vec<Change> = (gone > 0)
            .then(|| {
                Change::delete(tuple::role_member(
                    &role.to_string(),
                    &principal.to_string(),
                ))
            })
            .into_iter()
            .collect();
        self.finish(tx, workspace, &changes).await
    }

    /// The position of `principal`'s most senior role there (0: the base
    /// role only), for the role-position rule. The owner is above all.
    ///
    /// # Errors
    /// The database failed.
    pub async fn highest_position(&self, workspace: Uuid, principal: Uuid) -> Result<i32, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT coalesce(max(r.position), 0) AS "position!"
               FROM access.member_roles m JOIN access.roles r ON r.id = m.role_id
               WHERE m.workspace_id = $1 AND m.principal_id = $2
                 AND (m.until IS NULL OR m.until > now())"#,
            workspace,
            principal
        )
        .fetch_one(&self.pool)
        .await?)
    }

    // ── Who can do what ───────────────────────────────────────────────────

    /// `who` may use `capability` in the workspace (for good, or until
    /// `until_ms`).
    ///
    /// # Errors
    /// [`Error::NotFound`] for a role of another workspace; [`Error::Invalid`]
    /// for an end in the past.
    pub async fn grant(
        &self,
        workspace: Uuid,
        capability: Capability,
        who: Who,
        until_ms: Option<i64>,
        by: Option<Uuid>,
    ) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let (changes, _) =
            Self::grant_in(&mut tx, workspace, capability, who, until_ms, by).await?;
        self.finish(tx, workspace, &changes).await
    }

    /// [`Store::grant`] in the caller's transaction (`tx`): the
    /// relationship change for its outbox, written even when nothing
    /// changed (a touch is idempotent, and granting again mends SpiceDB if
    /// it drifted), and whether the grant changed (false: already granted,
    /// with the same end).
    ///
    /// # Errors
    /// As [`Store::grant`].
    pub async fn grant_in(
        tx: &mut PgConnection,
        workspace: Uuid,
        capability: Capability,
        who: Who,
        until_ms: Option<i64>,
        by: Option<Uuid>,
    ) -> Result<(Vec<Change>, bool), Error> {
        future(until_ms)?;
        Self::subject_in(&mut *tx, workspace, who).await?;
        let set = sqlx::query!(
            "INSERT INTO access.workspace_grants
               (workspace_id, capability, subject_kind, subject_id, until, granted_by)
             VALUES ($1, $2, $3, $4, CASE WHEN $5::bigint IS NULL THEN NULL ELSE to_timestamp($5 / 1000.0) END, $6)
             ON CONFLICT (workspace_id, capability, subject_kind, subject_id) DO UPDATE
               SET until = EXCLUDED.until, granted_by = EXCLUDED.granted_by, granted_at = now()
               WHERE access.workspace_grants.until IS DISTINCT FROM EXCLUDED.until",
            workspace,
            capability.name(),
            who.kind(),
            who.id(),
            until_ms,
            by
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let t = tuple::grant(&workspace.to_string(), capability, &who.subject()).until(until_ms);
        Ok((vec![Change::touch(t)], set > 0))
    }

    /// `who` no longer may use `capability` (directly; a role they hold
    /// still may). Whether it was granted.
    ///
    /// # Errors
    /// The database failed.
    pub async fn revoke(
        &self,
        workspace: Uuid,
        capability: Capability,
        who: Who,
    ) -> Result<bool, Error> {
        let mut tx = self.pool.begin().await?;
        let changes = Self::revoke_in(&mut tx, workspace, capability, who).await?;
        self.finish(tx, workspace, &changes).await?;
        Ok(!changes.is_empty())
    }

    /// [`Store::revoke`] in the caller's transaction (`tx`): the
    /// relationship change for its outbox (none: it wasn't granted).
    ///
    /// # Errors
    /// The database failed.
    pub async fn revoke_in(
        tx: &mut PgConnection,
        workspace: Uuid,
        capability: Capability,
        who: Who,
    ) -> Result<Vec<Change>, Error> {
        let gone = sqlx::query!(
            "DELETE FROM access.workspace_grants
             WHERE workspace_id = $1 AND capability = $2 AND subject_kind = $3 AND subject_id = $4",
            workspace,
            capability.name(),
            who.kind(),
            who.id()
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let changes: Vec<Change> = (gone > 0)
            .then(|| {
                Change::delete(tuple::grant(
                    &workspace.to_string(),
                    capability,
                    &who.subject(),
                ))
            })
            .into_iter()
            .collect();
        Ok(changes)
    }

    // ── Channel access ────────────────────────────────────────────────────

    /// `who` is a `rule` (viewer, poster, manager) of `channel` (for good,
    /// or until `until_ms`).
    ///
    /// # Errors
    /// [`Error::NotFound`] for a role of another workspace; [`Error::Invalid`]
    /// for an end in the past.
    pub async fn set_access(
        &self,
        workspace: Uuid,
        channel: Uuid,
        rule: Rule,
        who: Who,
        until_ms: Option<i64>,
        by: Option<Uuid>,
    ) -> Result<(), Error> {
        future(until_ms)?;
        let mut tx = self.pool.begin().await?;
        Self::subject_in(&mut tx, workspace, who).await?;
        sqlx::query!(
            "INSERT INTO access.channel_access
               (channel_id, workspace_id, rule, subject_kind, subject_id, until, granted_by)
             VALUES ($1, $2, $3, $4, $5, CASE WHEN $6::bigint IS NULL THEN NULL ELSE to_timestamp($6 / 1000.0) END, $7)
             ON CONFLICT (channel_id, rule, subject_kind, subject_id) DO UPDATE
               SET until = EXCLUDED.until, granted_by = EXCLUDED.granted_by, granted_at = now()",
            channel,
            workspace,
            rule.name(),
            who.kind(),
            who.id(),
            until_ms,
            by
        )
        .execute(&mut *tx)
        .await?;
        let t = tuple::access(&channel.to_string(), rule, &who.subject()).until(until_ms);
        self.finish(tx, workspace, &[Change::touch(t)]).await
    }

    /// `who` is no longer a `rule` of `channel`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn remove_access(
        &self,
        workspace: Uuid,
        channel: Uuid,
        rule: Rule,
        who: Who,
    ) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let gone = sqlx::query!(
            "DELETE FROM access.channel_access
             WHERE channel_id = $1 AND workspace_id = $2 AND rule = $3
               AND subject_kind = $4 AND subject_id = $5",
            channel,
            workspace,
            rule.name(),
            who.kind(),
            who.id()
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let changes: Vec<Change> = (gone > 0)
            .then(|| Change::delete(tuple::access(&channel.to_string(), rule, &who.subject())))
            .into_iter()
            .collect();
        self.finish(tx, workspace, &changes).await
    }

    // ── Members leaving, bans, timeouts, mutes ────────────────────────────

    async fn forget_person(
        tx: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<Vec<Change>, Error> {
        let (ws, p) = (workspace.to_string(), principal.to_string());
        let mut changes = Vec::new();
        for role in sqlx::query_scalar!(
            "DELETE FROM access.member_roles WHERE workspace_id = $1 AND principal_id = $2
             RETURNING role_id",
            workspace,
            principal
        )
        .fetch_all(&mut *tx)
        .await?
        {
            changes.push(Change::delete(tuple::role_member(&role.to_string(), &p)));
        }
        let person = tuple::Subject::User(p);
        changes
            .extend(Self::drop_subject(tx, workspace, &ws, Who::Person(principal), &person).await?);
        // Rules screening (10.6): joining again asks again.
        changes.extend(Self::forget_agreement(tx, workspace, principal).await?);
        Ok(changes)
    }

    /// A member left or was kicked: their roles, grants and channel access
    /// there go. (Their membership itself is directory's: the app removes
    /// both in one transaction with [`Store::forget_member_in`], 4.5.)
    ///
    /// # Errors
    /// The database failed.
    pub async fn forget_member(&self, workspace: Uuid, principal: Uuid) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let changes = Self::forget_person(&mut tx, workspace, principal).await?;
        self.finish(tx, workspace, &changes).await
    }

    /// [`Store::forget_member`] in the caller's transaction, with
    /// directory's leaving (4.5): the changes for the caller to record in
    /// the outbox with directory's, in the same transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn forget_member_in(
        tx: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<Vec<Change>, Error> {
        Self::forget_person(tx, workspace, principal).await
    }

    /// Bans `principal`: everything there is taken, until lifted. Their
    /// roles, grants and channel access go too. Banning again does nothing.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a reason over 512 characters.
    pub async fn ban(
        &self,
        workspace: Uuid,
        principal: Uuid,
        why: Option<&str>,
        by: Uuid,
    ) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let changes = Self::ban_in(&mut tx, workspace, principal, why, by)
            .await?
            .unwrap_or_default();
        self.finish(tx, workspace, &changes).await
    }

    /// Lifts the ban (kept in the history).
    ///
    /// # Errors
    /// The database failed.
    pub async fn lift_ban(&self, workspace: Uuid, principal: Uuid, by: Uuid) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let changes: Vec<Change> = Self::lift_ban_in(&mut tx, workspace, principal, by)
            .await?
            .map(|(_, c)| c)
            .into_iter()
            .collect();
        self.finish(tx, workspace, &changes).await
    }

    /// Times `principal` out in the whole workspace until `until_ms` (look
    /// and read only), replacing a timeout in force.
    ///
    /// # Errors
    /// [`Error::Invalid`] for an end in the past or a long reason.
    pub async fn time_out(
        &self,
        workspace: Uuid,
        principal: Uuid,
        until_ms: i64,
        why: Option<&str>,
        by: Uuid,
    ) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let change = Self::time_out_in(&mut tx, workspace, principal, until_ms, why, by).await?;
        self.finish(tx, workspace, &[change]).await
    }

    /// Ends `principal`'s timeout now.
    ///
    /// # Errors
    /// The database failed.
    pub async fn end_time_out(&self, workspace: Uuid, principal: Uuid) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let changes: Vec<Change> = Self::end_time_out_in(&mut tx, workspace, principal)
            .await?
            .into_iter()
            .collect();
        self.finish(tx, workspace, &changes).await
    }

    /// Mutes `principal` in `channel` until `until_ms` (look and read, no
    /// posting or reacting), replacing a mute in force.
    ///
    /// # Errors
    /// [`Error::Invalid`] for an end in the past or a long reason.
    pub async fn mute(
        &self,
        workspace: Uuid,
        channel: Uuid,
        principal: Uuid,
        until_ms: i64,
        why: Option<&str>,
        by: Uuid,
    ) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let changes =
            Self::mute_in(&mut tx, (workspace, channel), principal, until_ms, why, by).await?;
        self.finish(tx, workspace, &changes).await
    }

    /// [`Store::mute`] in the caller's transaction (`tx`), with the
    /// relationship change for its outbox.
    ///
    /// # Errors
    /// As [`Store::mute`].
    pub async fn mute_in(
        tx: &mut PgConnection,
        (workspace, channel): (Uuid, Uuid),
        principal: Uuid,
        until_ms: i64,
        why: Option<&str>,
        by: Uuid,
    ) -> Result<Vec<Change>, Error> {
        future(Some(until_ms))?;
        reason(why)?;
        sqlx::query!(
            "UPDATE access.channel_mutes SET during = tstzrange(lower(during), now())
             WHERE channel_id = $1 AND principal_id = $2 AND during @> now()",
            channel,
            principal
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO access.channel_mutes (channel_id, workspace_id, principal_id, during, reason, set_by)
             VALUES ($1, $2, $3, tstzrange(now(), to_timestamp($4::bigint / 1000.0)), $5, $6)",
            channel,
            workspace,
            principal,
            until_ms,
            why,
            by
        )
        .execute(&mut *tx)
        .await?;
        let t = tuple::muted(&channel.to_string(), &principal.to_string(), until_ms);
        Ok(vec![Change::touch(t)])
    }

    /// Ends `principal`'s mute in `channel` now. Whether one was in force.
    ///
    /// # Errors
    /// The database failed.
    pub async fn unmute(
        &self,
        workspace: Uuid,
        channel: Uuid,
        principal: Uuid,
    ) -> Result<bool, Error> {
        let mut tx = self.pool.begin().await?;
        let changes = Self::unmute_in(&mut tx, channel, principal).await?;
        self.finish(tx, workspace, &changes).await?;
        Ok(!changes.is_empty())
    }

    /// [`Store::unmute`] in the caller's transaction (`tx`): the
    /// relationship change for its outbox (none: no mute was in force).
    ///
    /// # Errors
    /// The database failed.
    pub async fn unmute_in(
        tx: &mut PgConnection,
        channel: Uuid,
        principal: Uuid,
    ) -> Result<Vec<Change>, Error> {
        let ended = sqlx::query!(
            "UPDATE access.channel_mutes SET during = tstzrange(lower(during), now())
             WHERE channel_id = $1 AND principal_id = $2 AND during @> now()",
            channel,
            principal
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let changes: Vec<Change> = (ended > 0)
            .then(|| {
                Change::delete(tuple::muted(
                    &channel.to_string(),
                    &principal.to_string(),
                    0,
                ))
            })
            .into_iter()
            .collect();
        Ok(changes)
    }

    // ── Other modules' facts ──────────────────────────────────────────────

    /// A new workspace's defaults (slices 4.1 and 5.1; docs/03 §5.3,
    /// docs/design/workspace-kinds.md), written in the caller's
    /// transaction (with directory's and conversation's rows):
    ///
    /// - the base role "Member" (everyone's): in a team it may manage
    ///   invites, create channels, pin messages and mention everyone; in a
    ///   community it may manage invites;
    /// - "Admin": every capability; "Moderator": manage and pin messages,
    ///   kick, ban and time out members, view the audit log;
    /// - each of the template's `channels` is seen by the base role; who
    ///   posts follows its [`Posters`]: the base role, or the Moderator and
    ///   Admin roles, or the Admin role.
    ///
    /// The owner holds no role: they can do everything. Returns the
    /// relationship changes, for the caller's [`outbox::record`] (with its
    /// own facts) before it commits.
    ///
    /// # Errors
    /// The database failed (the workspace already has roles, say).
    pub async fn new_workspace(
        conn: &mut PgConnection,
        workspace: Uuid,
        template: Template,
        channels: &[(Uuid, Posters)],
        by: Uuid,
    ) -> Result<Vec<Change>, Error> {
        let ws = workspace.to_string();
        let mut changes = Vec::new();
        // In position order: Member (the base role), Moderator, Admin.
        let mut ids = Vec::with_capacity(3);
        for DefaultRole {
            name,
            color,
            position,
            hoist,
            mentionable,
            caps,
        } in default_roles(template)
        {
            let id = Uuid::now_v7();
            let is_base = position == 0;
            sqlx::query!(
                "INSERT INTO access.roles (id, workspace_id, name, color, position, is_base, hoist, mentionable)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                id,
                workspace,
                name,
                color,
                position,
                is_base,
                hoist,
                mentionable
            )
            .execute(&mut *conn)
            .await?;
            let r = id.to_string();
            if is_base {
                changes.push(Change::touch(tuple::base_role(&r, &ws)));
            }
            let subject = tuple::Subject::Role(r);
            for cap in caps {
                sqlx::query!(
                    "INSERT INTO access.workspace_grants
                       (workspace_id, capability, subject_kind, subject_id, granted_by)
                     VALUES ($1, $2, $3, $4, $5)",
                    workspace,
                    cap.name(),
                    Who::Role(id).kind(),
                    id,
                    by
                )
                .execute(&mut *conn)
                .await?;
                changes.push(Change::touch(tuple::grant(&ws, *cap, &subject)));
            }
            ids.push(Who::Role(id));
        }
        let [everyone, moderators, admins] = ids[..] else {
            return Err(Error::NotFound("default roles"));
        };
        for &(channel, posters) in channels {
            let (seeing, posting): (&[Who], &[Who]) = match posters {
                Posters::Everyone => (&[everyone], &[everyone]),
                Posters::Moderators => (&[everyone], &[moderators, admins]),
                Posters::Admins => (&[everyone], &[admins]),
                Posters::ModeratorsOnly => (&[moderators, admins], &[moderators, admins]),
            };
            for who in seeing {
                changes
                    .push(insert_access(conn, workspace, channel, Rule::Viewer, *who, by).await?);
            }
            for who in posting {
                changes
                    .push(insert_access(conn, workspace, channel, Rule::Poster, *who, by).await?);
            }
        }
        Ok(changes)
    }

    /// A new public channel's access (slice 5.1), in the caller's
    /// transaction: everyone (the base role) sees it and posts in it, and
    /// its creator manages it (its settings and access). Returns the
    /// relationship changes for the caller's [`outbox::record`].
    ///
    /// # Errors
    /// [`Error::NotFound`] when the workspace has no base role; the
    /// database failed.
    pub async fn new_channel(
        conn: &mut PgConnection,
        workspace: Uuid,
        channel: Uuid,
        creator: Uuid,
    ) -> Result<Vec<Change>, Error> {
        let base = sqlx::query_scalar!(
            "SELECT id FROM access.roles WHERE workspace_id = $1 AND is_base",
            workspace
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NotFound("base role"))?;
        let everyone = Who::Role(base);
        let mut changes = Vec::with_capacity(3);
        for rule in [Rule::Viewer, Rule::Poster] {
            changes.push(insert_access(conn, workspace, channel, rule, everyone, creator).await?);
        }
        changes.push(
            insert_access(
                conn,
                workspace,
                channel,
                Rule::Manager,
                Who::Person(creator),
                creator,
            )
            .await?,
        );
        Ok(changes)
    }

    /// Which of `workspace`'s channels are public: the base role is a
    /// viewer (for good, or not yet ended). The rest are private; that is
    /// derived here, never stored (docs/03 §5.4).
    ///
    /// # Errors
    /// The database failed.
    pub async fn public_channels(&self, workspace: Uuid) -> Result<HashSet<Uuid>, Error> {
        let mut conn = self.pool.acquire().await?;
        Self::public_channels_in(&mut conn, workspace).await
    }

    /// The same, on the caller's connection.
    ///
    /// # Errors
    /// The database failed.
    pub async fn public_channels_in(
        conn: &mut PgConnection,
        workspace: Uuid,
    ) -> Result<HashSet<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT a.channel_id FROM access.channel_access a
             JOIN access.roles r ON r.id = a.subject_id AND r.is_base
             WHERE a.workspace_id = $1 AND a.rule = 'viewer' AND a.subject_kind = 0
               AND (a.until IS NULL OR a.until > now())",
            workspace
        )
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect())
    }

    /// Slice 5.1's backfill for a workspace made before it, from its
    /// `template` (its kind): `create_channels` for every role that may
    /// manage every channel (Admin), and in a team the base role's
    /// `create_channels`, `pin_messages` and `mention_everyone` (what a
    /// team's Member has from 5.1). Grants already there are kept as they
    /// are; each one written goes through the outbox to SpiceDB.
    ///
    /// Runs once per workspace (`access.backfills`): again, it changes
    /// nothing, even if an owner has since taken a grant away. Returns the
    /// grants written.
    ///
    /// # Errors
    /// The database failed.
    pub async fn backfill_channel_creation(
        pool: &PgPool,
        workspace: Uuid,
        template: Template,
    ) -> Result<usize, Error> {
        let mut tx = pool.begin().await?;
        let first = sqlx::query!(
            "INSERT INTO access.backfills (name, workspace_id) VALUES ($1, $2)
             ON CONFLICT (name, workspace_id) DO NOTHING",
            BACKFILL_5_1,
            workspace
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if first == 0 {
            tx.commit().await?;
            return Ok(0);
        }
        let mut wanted: Vec<(Uuid, Capability)> = sqlx::query_scalar!(
            "SELECT subject_id FROM access.workspace_grants
             WHERE workspace_id = $1 AND capability = $2 AND subject_kind = 0",
            workspace,
            Capability::ManageChannels.name()
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|role| (role, Capability::CreateChannels))
        .collect();
        if template == Template::Team
            && let Some(base) = sqlx::query_scalar!(
                "SELECT id FROM access.roles WHERE workspace_id = $1 AND is_base",
                workspace
            )
            .fetch_optional(&mut *tx)
            .await?
        {
            wanted.extend(
                TEAM_MEMBER
                    .iter()
                    .filter(|c| **c != Capability::ManageInvites)
                    .map(|c| (base, *c)),
            );
        }
        let ws = workspace.to_string();
        let mut changes = Vec::new();
        for (role, cap) in wanted {
            let written = sqlx::query!(
                "INSERT INTO access.workspace_grants
                   (workspace_id, capability, subject_kind, subject_id)
                 VALUES ($1, $2, 0, $3)
                 ON CONFLICT (workspace_id, capability, subject_kind, subject_id) DO NOTHING",
                workspace,
                cap.name(),
                role
            )
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if written > 0 {
                changes.push(Change::touch(tuple::grant(
                    &ws,
                    cap,
                    &Who::Role(role).subject(),
                )));
            }
        }
        if !changes.is_empty() {
            // Only grants, nothing to revoke here at commit; the server's
            // relay picks the rows up (it polls), so nobody is woken.
            let _additions_only = outbox::record(&mut tx, workspace, &changes).await?;
        }
        tx.commit().await?;
        Ok(changes.len())
    }

    /// Whether `principal` is banned from `workspace` now (joining is
    /// refused; slice 4.2). In the caller's transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn banned(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<bool, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (
                 SELECT 1 FROM access.bans
                 WHERE workspace_id = $1 AND principal_id = $2 AND upper_inf(during)
               ) AS "banned!""#,
            workspace,
            principal
        )
        .fetch_one(&mut *conn)
        .await?)
    }

    /// Relationships whose truth is another module's (see [`EXTERNAL`]):
    /// owners and members (directory), channels, threads and DM
    /// participants (conversation). Those modules call
    /// [`outbox::record`] in their own transactions; this is the same in a
    /// transaction of its own (tests, tools, until they exist).
    ///
    /// # Errors
    /// [`Error::Invalid`] for a relationship access keeps itself.
    pub async fn write_facts(&self, aggregate: Uuid, changes: &[Change]) -> Result<(), Error> {
        if let Some(c) = changes
            .iter()
            .find(|c| !EXTERNAL.contains(&(c.tuple.resource_type, c.tuple.relation.as_str())))
        {
            return Err(Error::Invalid(format!(
                "{} isn't another module's fact",
                c.tuple
            )));
        }
        let tx = self.pool.begin().await?;
        self.finish(tx, aggregate, changes).await
    }
}
