//! The role editor (slice 10.1; docs/03 §5.3): making, changing, ordering
//! and deleting roles. Grants and who holds which are [`super::role_grants`].
//!
//! - **Who may:** a member with `manage_roles` (decision cache; the owner
//!   has every capability).
//! - **The order is the application's** (docs/03 §5.3, owner decision
//!   2026-12-05): nobody changes a role at or above their own most senior
//!   one; the owner, a person, is above every role. A new role lands just
//!   above the base role, so it is below whoever made it. A reorder keeps
//!   the roles at or above the caller's where they are.
//! - The base role ("Member", everyone's) keeps its name and place and
//!   can't be deleted; what it may do is changed with grants.
//! - Everyone in the workspace hears each change (roles show in the member
//!   list, chips and the `@` picker). Deleting a role takes who holds it,
//!   its grants and its channel access with it, in one transaction with
//!   the outbox (the revocations deny at once).
//! - Each change is in the workspace's audit log (10.5), written in its
//!   transaction ([`super::audit_log`]).

use kizuna_contract_access::{self as contract, Message as _, roles};
use kizuna_contract_audit as audit;
use kizuna_contract_authz::Capability;
use kizuna_module_access::{Question, RoleEdit, RoleRow, Store, Who};
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::{Affected, Error, MALFORMED, Workspaces, unavailable};

/// A change everyone in the workspace hears: the reply's value, and the
/// events (type, payload) for each of `audience`.
#[derive(Debug, Clone, PartialEq)]
pub struct Announced<T> {
    pub value: T,
    pub audience: Vec<Uuid>,
    pub events: Vec<(&'static str, Vec<u8>)>,
    /// Whose permissions it may have changed (10.3).
    pub affected: Option<Affected>,
}

impl<T> Announced<T> {
    /// It may have changed anyone's permissions there (a role's grants,
    /// deletion or place), when it changed anything.
    pub(super) fn affecting_everyone(mut self, workspace: Uuid) -> Self {
        if !self.events.is_empty() {
            self.affected = Some(Affected {
                workspace,
                people: self.audience.clone(),
            });
        }
        self
    }

    /// It may have changed `who`'s: a role's, everyone's; a person's, theirs.
    pub(super) fn affecting(self, workspace: Uuid, who: Who) -> Self {
        match who {
            Who::Role(_) => self.affecting_everyone(workspace),
            Who::Person(person) if !self.events.is_empty() => Self {
                affected: Some(Affected::one(workspace, person)),
                ..self
            },
            Who::Person(_) => self,
        }
    }
}

/// Where the caller stands for the role editor.
#[derive(Debug, Clone, Copy)]
pub(super) struct Standing {
    pub workspace: Uuid,
    /// Their most senior role's position; the owner: above every role.
    pub position: i32,
    pub owner: bool,
    /// The workspace's members (the base role's count).
    pub members: i32,
}

pub(super) fn uuid(raw: &[u8]) -> Result<Uuid, Error> {
    Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))
}

/// A store refusal as the client sees it.
pub(super) fn store_error(e: kizuna_module_access::Error) -> Error {
    match e {
        kizuna_module_access::Error::NotFound(_) => Error::NotFound(roles::NO_SUCH_ROLE.into()),
        kizuna_module_access::Error::Invalid(why) => Error::Invalid(why),
        other => unavailable(other),
    }
}

pub(super) fn to_contract_role(r: RoleRow, workspace: Uuid, count: i64) -> contract::Role {
    contract::Role {
        id: r.id.as_bytes().to_vec(),
        workspace_id: workspace.as_bytes().to_vec(),
        name: r.name,
        colour: r.color,
        position: r.position,
        is_base: r.is_base,
        hoist: r.hoist,
        mentionable: r.mentionable,
        member_count: u32::try_from(count).unwrap_or(0),
    }
}

impl Workspaces {
    /// `principal`'s standing in `workspace`, if they're a member.
    pub(super) async fn standing(
        &self,
        principal: Uuid,
        workspace: Uuid,
    ) -> Result<Standing, Error> {
        let view = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(contract::NOT_A_MEMBER))?;
        let owner = view.owner_id == principal;
        let position = if owner {
            roles::OWNER_POSITION
        } else {
            self.access
                .store()
                .highest_position(workspace, principal)
                .await
                .map_err(unavailable)?
        };
        Ok(Standing {
            workspace,
            position,
            owner,
            members: view.member_count,
        })
    }

    /// As [`Workspaces::standing`], for someone who may manage roles.
    pub(super) async fn role_manager(
        &self,
        principal: Uuid,
        workspace: Uuid,
    ) -> Result<Standing, Error> {
        let standing = self.standing(principal, workspace).await?;
        let may = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Workspace {
                    workspace,
                    capability: Capability::ManageRoles,
                },
            )
            .await;
        if may {
            Ok(standing)
        } else {
            Err(Error::Forbidden(roles::NO_MANAGE_ROLES))
        }
    }

    /// A role of a workspace `principal` may change: below their own, not
    /// the base role. The role, and the caller's standing.
    async fn editable_role(
        &self,
        principal: Uuid,
        raw: &[u8],
    ) -> Result<(RoleRow, Standing), Error> {
        let id = uuid(raw)?;
        let (workspace, role) = self
            .access
            .store()
            .role(id)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(roles::NO_SUCH_ROLE.into()))?;
        // Someone outside the workspace learns nothing about its roles.
        let standing = match self.role_manager(principal, workspace).await {
            Err(Error::Forbidden(contract::NOT_A_MEMBER)) => {
                return Err(Error::NotFound(roles::NO_SUCH_ROLE.into()));
            }
            other => other?,
        };
        if role.is_base {
            return Err(Error::Invalid(roles::BASE_ROLE_FIXED.into()));
        }
        if role.position >= standing.position {
            return Err(Error::Forbidden(roles::ROLE_ABOVE));
        }
        Ok((role, standing))
    }

    pub(super) async fn announce<T>(
        &self,
        workspace: Uuid,
        value: T,
        events: Vec<(&'static str, Vec<u8>)>,
    ) -> Result<Announced<T>, Error> {
        let audience = if events.is_empty() {
            Vec::new()
        } else {
            self.directory
                .members(workspace)
                .await
                .map_err(unavailable)?
        };
        Ok(Announced {
            value,
            audience,
            events,
            affected: None,
        })
    }

    /// How many hold `role` now.
    async fn held_by(&self, standing: &Standing, role: &RoleRow) -> Result<i64, Error> {
        if role.is_base {
            return Ok(i64::from(standing.members));
        }
        Ok(self
            .access
            .store()
            .role_counts(standing.workspace)
            .await
            .map_err(unavailable)?
            .get(&role.id)
            .copied()
            .unwrap_or(0))
    }

    /// A new role just above the base role, allowed nothing yet.
    ///
    /// # Errors
    /// `Forbidden` without `manage_roles` or a role of one's own (the
    /// owner needs none); `Invalid` for a bad name or colour, or past
    /// [`roles::ROLES_MAX`]; `Unavailable` when a module fails.
    pub async fn create_role(
        &self,
        principal: Uuid,
        asked: &roles::CreateRole,
    ) -> Result<Announced<contract::Role>, Error> {
        let workspace = uuid(&asked.workspace_id)?;
        let name = roles::role_name(&asked.name).map_err(|why| Error::Invalid(why.into()))?;
        let colour = asked
            .colour
            .map(roles::colour)
            .transpose()
            .map_err(|why| Error::Invalid(why.into()))?;
        let standing = self.role_manager(principal, workspace).await?;
        if standing.position < 1 {
            return Err(Error::Forbidden(roles::NO_ROLE_OF_YOUR_OWN));
        }
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let made = Store::add_role_in(
            &mut tx,
            workspace,
            &name,
            colour,
            asked.hoist,
            asked.mentionable,
            roles::ROLES_MAX,
        )
        .await
        .map_err(|e| match e {
            kizuna_module_access::Error::Invalid(_) => Error::Invalid(roles::TOO_MANY_ROLES.into()),
            other => store_error(other),
        })?;
        audit_log::role_created(workspace, principal, &made)
            .write(&mut tx)
            .await?;
        tx.commit().await.map_err(unavailable)?;
        tracing::info!(%workspace, role = %made.id, by = %principal, "role created");
        let role = to_contract_role(made, workspace, 0);
        let event = role.encode_to_vec();
        self.announce(workspace, role, vec![(roles::ROLE_CREATED, event)])
            .await
    }

    /// Changes a role's name, colour, mentionable or hoist.
    ///
    /// # Errors
    /// `NotFound` for a role that isn't there; `Forbidden` without
    /// `manage_roles` or for a role at or above the caller's; `Invalid` for
    /// the base role, a bad name or colour; `Unavailable`.
    pub async fn update_role(
        &self,
        principal: Uuid,
        asked: &roles::UpdateRole,
    ) -> Result<Announced<contract::Role>, Error> {
        let name = asked
            .name
            .as_deref()
            .map(roles::role_name)
            .transpose()
            .map_err(|why| Error::Invalid(why.into()))?;
        let colour = if asked.clear_colour {
            Some(None)
        } else {
            asked
                .colour
                .map(|c| roles::colour(c).map(Some))
                .transpose()
                .map_err(|why| Error::Invalid(why.into()))?
        };
        let (role, standing) = self.editable_role(principal, &asked.role_id).await?;
        let edit = RoleEdit {
            name,
            color: colour,
            mentionable: asked.mentionable,
            hoist: asked.hoist,
        };
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let (now, was) = Store::update_role_in(&mut tx, standing.workspace, role.id, &edit)
            .await
            .map_err(store_error)?;
        let changed = now != was;
        if changed {
            audit_log::role_updated(standing.workspace, principal, &was, &now)
                .write(&mut tx)
                .await?;
        }
        tx.commit().await.map_err(unavailable)?;
        let count = self.held_by(&standing, &now).await?;
        let role = to_contract_role(now, standing.workspace, count);
        let events = if changed {
            tracing::info!(workspace = %standing.workspace, role = %role_id(&role), by = %principal, "role updated");
            vec![(roles::ROLE_UPDATED, role.encode_to_vec())]
        } else {
            Vec::new()
        };
        self.announce(standing.workspace, role, events).await
    }

    /// Puts the roles in the asked order; those at or above the caller's
    /// own stay where they are.
    ///
    /// # Errors
    /// `Forbidden` without `manage_roles` or when a role at or above the
    /// caller's would move; `Invalid` unless every role but the base role
    /// is named once; `Unavailable`.
    pub async fn reorder_roles(
        &self,
        principal: Uuid,
        asked: &roles::ReorderRoles,
    ) -> Result<Announced<contract::Roles>, Error> {
        let workspace = uuid(&asked.workspace_id)?;
        let order = asked
            .role_ids
            .iter()
            .map(|r| uuid(r))
            .collect::<Result<Vec<Uuid>, Error>>()?;
        let standing = self.role_manager(principal, workspace).await?;
        let store = self.access.store();
        let before: Vec<RoleRow> = store
            .roles(workspace)
            .await
            .map_err(unavailable)?
            .into_iter()
            .filter(|r| !r.is_base)
            .collect();
        let mut named = order.clone();
        named.sort_unstable();
        named.dedup();
        if named.len() != order.len() || named.len() != before.len() {
            return Err(Error::Invalid(roles::BAD_ORDER.into()));
        }
        // Roles at or above the caller's are the first of the order (most
        // senior first): they must stay first, in the same order.
        let fixed = before
            .iter()
            .take_while(|r| r.position >= standing.position)
            .count();
        if before[..fixed]
            .iter()
            .zip(&order)
            .any(|(was, now)| was.id != *now)
        {
            return Err(Error::Forbidden(roles::ROLE_ABOVE));
        }
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let (moved, was) = Store::reorder_roles_in(&mut tx, workspace, &order)
            .await
            .map_err(|e| match e {
                kizuna_module_access::Error::Invalid(_) => Error::Invalid(roles::BAD_ORDER.into()),
                other => store_error(other),
            })?;
        if !moved.is_empty() {
            audit_log::roles_reordered(workspace, principal, &was, &order)
                .write(&mut tx)
                .await?;
        }
        tx.commit().await.map_err(unavailable)?;
        let counts = store.role_counts(workspace).await.map_err(unavailable)?;
        let count = |id: &Uuid| counts.get(id).copied().unwrap_or(0);
        let events: Vec<(&'static str, Vec<u8>)> = moved
            .into_iter()
            .map(|r| {
                let n = count(&r.id);
                (
                    roles::ROLE_UPDATED,
                    to_contract_role(r, workspace, n).encode_to_vec(),
                )
            })
            .collect();
        if !events.is_empty() {
            tracing::info!(%workspace, by = %principal, moved = events.len(), "roles reordered");
        }
        let all = self.roles_of_workspace(standing).await?;
        Ok(self
            .announce(workspace, all, events)
            .await?
            .affecting_everyone(workspace))
    }

    /// Deletes a role with who holds it, its grants and its channel access.
    ///
    /// # Errors
    /// As [`Workspaces::update_role`].
    pub async fn delete_role(
        &self,
        principal: Uuid,
        asked: &roles::DeleteRole,
    ) -> Result<Announced<roles::RoleDeleted>, Error> {
        let (role, standing) = self.editable_role(principal, &asked.role_id).await?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let changes = Store::delete_role_in(&mut tx, standing.workspace, role.id)
            .await
            .map_err(store_error)?;
        let entry = Logged::new(standing.workspace, principal, audit::ROLE_DELETED)
            .on(audit_log::ROLE, role.id, role.name.clone())
            .set("name", role.name.clone(), "");
        self.commit_logged(tx, standing.workspace, &changes, Some(&entry))
            .await?;
        tracing::info!(workspace = %standing.workspace, role = %role.id, by = %principal, "role deleted");
        let gone = roles::RoleDeleted {
            workspace_id: standing.workspace.as_bytes().to_vec(),
            role_id: role.id.as_bytes().to_vec(),
        };
        let event = gone.encode_to_vec();
        Ok(self
            .announce(standing.workspace, gone, vec![(roles::ROLE_DELETED, event)])
            .await?
            .affecting_everyone(standing.workspace))
    }

    /// Every role of the workspace with its count, every grant in force and
    /// the caller's position (`access.fetch_roles`; the editor's reorder).
    pub(super) async fn roles_of_workspace(
        &self,
        standing: Standing,
    ) -> Result<contract::Roles, Error> {
        let store = self.access.store();
        let workspace = standing.workspace;
        let (rows, counts, grants) = tokio::try_join!(
            store.roles(workspace),
            store.role_counts(workspace),
            store.grants(workspace),
        )
        .map_err(unavailable)?;
        Ok(contract::Roles {
            roles: rows
                .into_iter()
                .map(|r| {
                    let n = if r.is_base {
                        i64::from(standing.members)
                    } else {
                        counts.get(&r.id).copied().unwrap_or(0)
                    };
                    to_contract_role(r, workspace, n)
                })
                .collect(),
            grants: grants
                .into_iter()
                .map(|g| super::role_grants::to_contract_grant(workspace, g))
                .collect(),
            my_position: standing.position,
        })
    }
}

fn role_id(role: &contract::Role) -> Uuid {
    Uuid::from_slice(&role.id).unwrap_or_default()
}

#[cfg(test)]
#[path = "roles_tests.rs"]
mod tests;
