//! Who can do what (slice 10.1; docs/03 §5.3): a matrix checkbox
//! (`access.grant` / `access.revoke` for a role), a capability shared with
//! one person for good or for a while, and the roles a member holds
//! (`access.set_member_roles`). Each is one transaction with its
//! relationships in the authz outbox; a revocation denies at once, a grant
//! counts once the relay has it.
//!
//! The order applies (docs/03 §5.3): nobody grants to, or changes the roles
//! of, a role or a person at or above their own most senior role (the
//! owner is above every role), and each role given or taken must be below
//! it too. Nobody shares a capability they don't have themselves.

use std::collections::HashMap;

use kizuna_contract_access::{Message as _, roles};
use kizuna_contract_audit as audit;
use kizuna_contract_authz::Capability;
use kizuna_module_access::{GrantRow, Held, Resource, Store, Who};
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::roles::{Announced, Standing, store_error, uuid};
use super::{Error, Workspaces, unavailable};

/// What a grant or revoke is on, for its entry: a role or a person.
fn target_kind(who: Who) -> &'static str {
    match who {
        Who::Role(_) => audit_log::ROLE,
        Who::Person(_) => audit_log::PERSON,
    }
}

pub(super) fn to_contract_grant(workspace: Uuid, g: GrantRow) -> roles::WorkspaceGrant {
    let (role_id, principal_id) = match g.who {
        Who::Role(id) => (id.as_bytes().to_vec(), Vec::new()),
        Who::Person(id) => (Vec::new(), id.as_bytes().to_vec()),
    };
    roles::WorkspaceGrant {
        workspace_id: workspace.as_bytes().to_vec(),
        capability: g.capability.name().to_owned(),
        role_id,
        principal_id,
        until_ms: g.until_ms.unwrap_or(0),
    }
}

fn to_contract_held(workspace: Uuid, person: Uuid, held: &[Held]) -> roles::MemberRoles {
    roles::MemberRoles {
        workspace_id: workspace.as_bytes().to_vec(),
        principal_id: person.as_bytes().to_vec(),
        roles: held
            .iter()
            .map(|(r, until)| roles::HeldRole {
                role_id: r.as_bytes().to_vec(),
                until_ms: until.unwrap_or(0),
            })
            .collect(),
    }
}

fn capability(name: &str) -> Result<Capability, Error> {
    Capability::from_name(name).ok_or_else(|| Error::Invalid(roles::UNKNOWN_CAPABILITY.into()))
}

impl Workspaces {
    /// Where `person` stands there: their most senior role's position, the
    /// owner above all. Refused unless they're a member.
    pub(super) async fn position_of(&self, workspace: Uuid, person: Uuid) -> Result<i32, Error> {
        let view = self
            .directory
            .membership(workspace, person)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::Invalid(roles::NOT_A_MEMBER_THERE.into()))?;
        if view.owner_id == person {
            return Ok(roles::OWNER_POSITION);
        }
        self.access
            .store()
            .highest_position(workspace, person)
            .await
            .map_err(unavailable)
    }

    /// The role or person a grant names, if below the caller.
    async fn grantee(&self, standing: &Standing, role: &[u8], person: &[u8]) -> Result<Who, Error> {
        match (role.is_empty(), person.is_empty()) {
            (false, true) => {
                let id = uuid(role)?;
                let (ws, row) = self
                    .access
                    .store()
                    .role(id)
                    .await
                    .map_err(unavailable)?
                    .filter(|(ws, _)| *ws == standing.workspace)
                    .ok_or_else(|| Error::NotFound(roles::NO_SUCH_ROLE.into()))?;
                debug_assert_eq!(ws, standing.workspace);
                if row.position >= standing.position {
                    return Err(Error::Forbidden(roles::ROLE_ABOVE));
                }
                Ok(Who::Role(id))
            }
            (true, false) => {
                let id = uuid(person)?;
                if self.position_of(standing.workspace, id).await? >= standing.position {
                    return Err(Error::Forbidden(roles::PERSON_ABOVE));
                }
                Ok(Who::Person(id))
            }
            _ => Err(Error::Invalid(roles::ROLE_OR_PERSON.into())),
        }
    }

    /// Refused unless `principal` may use `capability` themselves.
    async fn their_own(
        &self,
        principal: Uuid,
        standing: &Standing,
        capability: Capability,
    ) -> Result<(), Error> {
        if standing.owner {
            return Ok(());
        }
        let d = self
            .access
            .authorizer()
            .decide(principal, Resource::Workspace(standing.workspace))
            .await;
        if d.can(capability) {
            Ok(())
        } else {
            Err(Error::Forbidden(roles::NOT_YOURS_TO_SHARE))
        }
    }

    /// A role or a person may use a capability, for good or until a time.
    ///
    /// # Errors
    /// `Invalid` for an unknown capability, a bad end, neither or both of
    /// a role and a person, or someone not a member; `NotFound` for a role
    /// that isn't there; `Forbidden` without `manage_roles`, for a role or
    /// person at or above the caller, or a capability not their own;
    /// `Unavailable`.
    pub async fn grant(
        &self,
        principal: Uuid,
        asked: &roles::Grant,
    ) -> Result<Announced<roles::WorkspaceGrant>, Error> {
        let workspace = uuid(&asked.workspace_id)?;
        let capability = capability(&asked.capability)?;
        let until = roles::until(asked.until_ms, super::files::now_ms())
            .map_err(|why| Error::Invalid(why.into()))?;
        let standing = self.role_manager(principal, workspace).await?;
        let who = self
            .grantee(&standing, &asked.role_id, &asked.principal_id)
            .await?;
        self.their_own(principal, &standing, capability).await?;
        let label = self.who_label(who).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let (changes, set) =
            Store::grant_in(&mut tx, workspace, capability, who, until, Some(principal))
                .await
                .map_err(store_error)?;
        // Already granted with the same end: nothing changed, so nothing is
        // logged or announced (as a ban of someone banned); the relationship
        // is still written, so granting again mends SpiceDB.
        let entry = set.then(|| {
            Logged::new(workspace, principal, audit::PERMISSION_GRANTED)
                .on(target_kind(who), who.id(), label)
                .set("capability", "", capability.name())
                .set("until", "", audit_log::ms(until))
        });
        self.commit_logged(tx, workspace, &changes, entry.as_ref())
            .await?;
        if set {
            tracing::info!(%workspace, capability = capability.name(), by = %principal, "grant set");
        }
        let value = to_contract_grant(
            workspace,
            GrantRow {
                capability,
                who,
                until_ms: until,
            },
        );
        let events = if set {
            vec![(roles::GRANT_SET, value.encode_to_vec())]
        } else {
            Vec::new()
        };
        Ok(self
            .announce(workspace, value, events)
            .await?
            .affecting(workspace, who))
    }

    /// The role or person no longer may (directly). Not granted: nothing
    /// changes.
    ///
    /// # Errors
    /// As [`Workspaces::grant`].
    pub async fn revoke(
        &self,
        principal: Uuid,
        asked: &roles::Revoke,
    ) -> Result<Announced<roles::WorkspaceGrant>, Error> {
        let workspace = uuid(&asked.workspace_id)?;
        let capability = capability(&asked.capability)?;
        let standing = self.role_manager(principal, workspace).await?;
        let who = self
            .grantee(&standing, &asked.role_id, &asked.principal_id)
            .await?;
        self.their_own(principal, &standing, capability).await?;
        let label = self.who_label(who).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let changes = Store::revoke_in(&mut tx, workspace, capability, who)
            .await
            .map_err(store_error)?;
        let was = !changes.is_empty();
        let entry = was.then(|| {
            Logged::new(workspace, principal, audit::PERMISSION_REVOKED)
                .on(target_kind(who), who.id(), label)
                .set("capability", capability.name(), "")
        });
        self.commit_logged(tx, workspace, &changes, entry.as_ref())
            .await?;
        if was {
            tracing::info!(%workspace, capability = capability.name(), by = %principal, "grant removed");
        }
        let value = to_contract_grant(
            workspace,
            GrantRow {
                capability,
                who,
                until_ms: None,
            },
        );
        let events = if was {
            vec![(roles::GRANT_REMOVED, value.encode_to_vec())]
        } else {
            Vec::new()
        };
        Ok(self
            .announce(workspace, value, events)
            .await?
            .affecting(workspace, who))
    }

    /// The asked member holds exactly the asked roles (besides the base
    /// role), each for good or until a time.
    ///
    /// # Errors
    /// `Invalid` for a role named twice, too many, the base role, a bad end
    /// or someone not a member; `NotFound` for a role that isn't there;
    /// `Forbidden` without `manage_roles`, for someone at or above the
    /// caller (but themselves) or a role given or taken at or above the
    /// caller's own; `Unavailable`.
    pub async fn set_member_roles(
        &self,
        principal: Uuid,
        asked: &roles::SetMemberRoles,
    ) -> Result<Announced<roles::MemberRoles>, Error> {
        let workspace = uuid(&asked.workspace_id)?;
        let person = uuid(&asked.principal_id)?;
        if asked.roles.len() > roles::HELD_MAX {
            return Err(Error::Invalid(roles::BAD_HELD.into()));
        }
        let now = super::files::now_ms();
        let mut wanted: Vec<Held> = Vec::with_capacity(asked.roles.len());
        for h in &asked.roles {
            let role = uuid(&h.role_id)?;
            let until = roles::until(h.until_ms, now).map_err(|why| Error::Invalid(why.into()))?;
            if wanted.iter().any(|(r, _)| *r == role) {
                return Err(Error::Invalid(roles::BAD_HELD.into()));
            }
            wanted.push((role, until));
        }
        let standing = self.role_manager(principal, workspace).await?;
        let theirs = self.position_of(workspace, person).await?;
        if person != principal && theirs >= standing.position {
            return Err(Error::Forbidden(roles::PERSON_ABOVE));
        }
        let store = self.access.store();
        let (all, had) = tokio::try_join!(store.roles(workspace), store.held(workspace, person))
            .map_err(unavailable)?;
        let positions: HashMap<Uuid, (i32, bool)> = all
            .iter()
            .map(|r| (r.id, (r.position, r.is_base)))
            .collect();
        let mut touched: Vec<Uuid> = wanted
            .iter()
            .filter(|w| !had.contains(w))
            .map(|(r, _)| *r)
            .collect();
        touched.extend(
            had.iter()
                .filter(|(r, _)| !wanted.iter().any(|(w, _)| w == r))
                .map(|(r, _)| *r),
        );
        for role in &touched {
            match positions.get(role) {
                None => return Err(Error::NotFound(roles::NO_SUCH_ROLE.into())),
                Some((_, true)) => return Err(Error::Invalid(roles::BASE_ROLE_FIXED.into())),
                Some((p, false)) if *p >= standing.position => {
                    return Err(Error::Forbidden(roles::ROLE_ABOVE));
                }
                Some(_) => {}
            }
        }
        let (added, removed) = if touched.is_empty() {
            (false, false)
        } else {
            let label = self.person_label(person).await;
            let mut tx = self.pool.begin().await.map_err(unavailable)?;
            let (set, changes) =
                Store::set_member_roles_in(&mut tx, workspace, person, &wanted, principal)
                    .await
                    .map_err(store_error)?;
            let names = |ids: &[Uuid]| -> String {
                let mut n: Vec<&str> = ids
                    .iter()
                    .filter_map(|id| all.iter().find(|r| r.id == *id).map(|r| r.name.as_str()))
                    .collect();
                n.sort_unstable();
                n.join(", ")
            };
            let now: Vec<Uuid> = wanted.iter().map(|(r, _)| *r).collect();
            let entry = (set.added || set.removed).then(|| {
                Logged::new(workspace, principal, audit::MEMBER_ROLES_CHANGED)
                    .on(audit_log::PERSON, person, label)
                    .set("roles", names(&set.had), names(&now))
            });
            self.commit_logged(tx, workspace, &changes, entry.as_ref())
                .await?;
            (set.added, set.removed)
        };
        let held = store.held(workspace, person).await.map_err(unavailable)?;
        let value = to_contract_held(workspace, person, &held);
        let kind = if added {
            Some(roles::ROLE_ASSIGNED)
        } else if removed {
            Some(roles::ROLE_UNASSIGNED)
        } else {
            None
        };
        let events = kind.map_or_else(Vec::new, |kind| {
            tracing::info!(%workspace, member = %person, by = %principal, "member roles set");
            vec![(kind, value.encode_to_vec())]
        });
        Ok(self
            .announce(workspace, value, events)
            .await?
            .affecting(workspace, Who::Person(person)))
    }
}
