//! Roles and grants (slice 10.1; `apps/kizuna/src/workspaces/roles.rs`,
//! `role_grants.rs`): the role editor's commands, checked in the server's
//! order, and who holds what.

use std::cmp::Reverse;

use kizuna_contract_access::roles as wire;

use super::{MockBackend, live};
use crate::backend::access::CAPABILITIES;
use crate::backend::{
    AccessReply, ApiError, ErrorCode, HeldRole, MemberRoles, PersonId, Role, RoleChange,
    RoleDeleted, RoleDraft, RoleId, Roles, Subject, Workspace, WorkspaceGrant, WorkspaceId,
};
use crate::mock::ME_ID;
use crate::mock_backend::directory::{forbidden, invalid};
use crate::mock_backend::messaging::new_id;

/// The server's `NOT_FOUND` for a role that isn't there (or that the
/// asker may not learn of).
fn no_role() -> ApiError {
    ApiError::new(ErrorCode::NotFound, wire::NO_SUCH_ROLE)
}

/// `roles` most senior first (by position, then id).
fn sort(roles: &mut [Role]) {
    roles.sort_by(|a, b| b.position.cmp(&a.position).then(a.id.cmp(&b.id)));
}

impl MockBackend {
    /// An end the contract takes (`None`: for good), at the mock's wall
    /// time; or `INVALID` (`BAD_UNTIL`).
    pub(super) fn until(&self, until_ms: Option<i64>) -> Result<Option<i64>, ApiError> {
        wire::until(until_ms.unwrap_or(0), self.now_ms).map_err(invalid)
    }

    /// `r` with how many hold it now (the base role: every member).
    fn counted(&self, w: &Workspace, r: &Role) -> Role {
        let member_count = if r.is_base {
            w.member_count
        } else {
            let holders = self
                .access
                .held
                .iter()
                .filter(|((ws, person), held)| {
                    *ws == w.id
                        && self.in_ws(w, *person)
                        && held
                            .iter()
                            .any(|h| h.role == r.id && live(h.until_ms, self.now_ms))
                })
                .count();
            u32::try_from(holders).unwrap_or(u32::MAX)
        };
        Role {
            member_count,
            ..r.clone()
        }
    }

    /// `w`'s roles as the server lists them: each with how many hold it,
    /// every grant in force, and the mock person's position.
    fn roles_list(&self, w: &Workspace) -> Roles {
        Roles {
            workspace: w.id,
            roles: self
                .roles_of(w.id)
                .iter()
                .map(|r| self.counted(w, r))
                .collect(),
            grants: self
                .access
                .grants
                .iter()
                .filter(|g| g.workspace == w.id && live(g.until_ms, self.now_ms))
                .cloned()
                .collect(),
            my_position: self.position(w, ME_ID),
        }
    }

    /// `access.fetch_roles`: any member's.
    pub(super) fn fetch_roles(&mut self, workspace: WorkspaceId) -> Result<AccessReply, ApiError> {
        let w = self.member_here(workspace)?;
        Ok(AccessReply::Roles(self.roles_list(&w)))
    }

    /// `access.create_role`: just above the base role, allowed nothing
    /// yet. Name and colour first, then who may (a role of one's own; the
    /// owner needs none), then how many there are.
    pub(super) fn create_role(&mut self, draft: &RoleDraft) -> Result<AccessReply, ApiError> {
        draft.check().map_err(invalid)?;
        let name = wire::role_name(&draft.name).map_err(invalid)?;
        let w = self.role_manager(draft.workspace)?;
        if self.position(&w, ME_ID) < 1 {
            return Err(forbidden(wire::NO_ROLE_OF_YOUR_OWN));
        }
        if self.roles_of(w.id).len() >= wire::ROLES_MAX {
            return Err(invalid(wire::TOO_MANY_ROLES));
        }
        let role = Role {
            id: new_id(&mut self.rng),
            workspace: w.id,
            name,
            colour: draft.colour,
            position: 1,
            is_base: false,
            hoist: draft.hoist,
            mentionable: draft.mentionable,
            member_count: 0,
        };
        if let Some(roles) = self.access.roles.get_mut(&w.id) {
            for r in roles.iter_mut().filter(|r| !r.is_base) {
                r.position = r.position.saturating_add(1);
            }
            roles.push(role.clone());
            sort(roles);
        }
        Ok(AccessReply::Role(role))
    }

    /// A role the mock person may change: below their own, not the base
    /// role. One of a workspace they aren't in is "no such role".
    fn editable_role(&mut self, id: RoleId) -> Result<(Workspace, Role), ApiError> {
        let (workspace, role) = self
            .access
            .roles
            .iter()
            .find_map(|(ws, roles)| roles.iter().find(|r| r.id == id).map(|r| (*ws, r.clone())))
            .ok_or_else(no_role)?;
        if !self.workspaces.iter().any(|w| w.id == workspace) {
            return Err(no_role());
        }
        let w = self.role_manager(workspace)?;
        if role.is_base {
            return Err(invalid(wire::BASE_ROLE_FIXED));
        }
        if role.position >= self.position(&w, ME_ID) {
            return Err(forbidden(wire::ROLE_ABOVE));
        }
        Ok((w, role))
    }

    /// `access.update_role`: what is set changes.
    pub(super) fn update_role(&mut self, change: &RoleChange) -> Result<AccessReply, ApiError> {
        change.check().map_err(invalid)?;
        let name = change
            .name
            .as_deref()
            .map(wire::role_name)
            .transpose()
            .map_err(invalid)?;
        let (w, mut role) = self.editable_role(change.role)?;
        if let Some(name) = name {
            role.name = name;
        }
        if let Some(colour) = change.colour {
            role.colour = colour;
        }
        if let Some(mentionable) = change.mentionable {
            role.mentionable = mentionable;
        }
        if let Some(hoist) = change.hoist {
            role.hoist = hoist;
        }
        if let Some(kept) = self
            .access
            .roles
            .get_mut(&w.id)
            .and_then(|roles| roles.iter_mut().find(|r| r.id == role.id))
        {
            kept.clone_from(&role);
        }
        Ok(AccessReply::Role(self.counted(&w, &role)))
    }

    /// `access.reorder_roles`: every role but the base named once, most
    /// senior first; those at or above the mock person's stay first, as
    /// they were. Anything moved may change what everyone may do.
    pub(super) fn reorder_roles(
        &mut self,
        workspace: WorkspaceId,
        order: &[RoleId],
    ) -> Result<AccessReply, ApiError> {
        let w = self.role_manager(workspace)?;
        let mine = self.position(&w, ME_ID);
        let before: Vec<Role> = self
            .roles_of(w.id)
            .iter()
            .filter(|r| !r.is_base)
            .cloned()
            .collect();
        let mut named = order.to_vec();
        named.sort_unstable();
        named.dedup();
        if named.len() != order.len()
            || named.len() != before.len()
            || before.iter().any(|r| !order.contains(&r.id))
        {
            return Err(invalid(wire::BAD_ORDER));
        }
        let fixed = before.iter().take_while(|r| r.position >= mine).count();
        if before
            .iter()
            .take(fixed)
            .zip(order)
            .any(|(was, now)| was.id != *now)
        {
            return Err(forbidden(wire::ROLE_ABOVE));
        }
        let mut moved = false;
        if let Some(roles) = self.access.roles.get_mut(&w.id) {
            let mut position = i32::try_from(order.len()).unwrap_or(i32::MAX);
            for id in order {
                if let Some(r) = roles.iter_mut().find(|r| r.id == *id)
                    && r.position != position
                {
                    r.position = position;
                    moved = true;
                }
                position = position.saturating_sub(1);
            }
            sort(roles);
        }
        if moved {
            self.permissions_changed(w.id);
        }
        Ok(AccessReply::Roles(self.roles_list(&w)))
    }

    /// `access.delete_role`: with who holds it, its grants and its channel
    /// access; it may change what everyone may do.
    pub(super) fn delete_role(&mut self, role: RoleId) -> Result<AccessReply, ApiError> {
        let (w, role) = self.editable_role(role)?;
        let gone = Subject::Role(role.id);
        if let Some(roles) = self.access.roles.get_mut(&w.id) {
            roles.retain(|r| r.id != role.id);
        }
        for held in self.access.held.values_mut() {
            held.retain(|h| h.role != role.id);
        }
        self.access.grants.retain(|g| g.to != gone);
        for list in self.access.lists.values_mut() {
            list.retain(|e| e.who != gone);
        }
        self.permissions_changed(w.id);
        Ok(AccessReply::RoleDeleted(RoleDeleted {
            workspace: w.id,
            role: role.id,
        }))
    }

    /// `access.set_member_roles`: the person holds exactly these (besides
    /// the base role). The list first (how many, each end, each once), then
    /// who may, the person (themself, or someone below), then each role
    /// given or taken (there, not the base, below the mock person's).
    pub(super) fn set_member_roles(
        &mut self,
        workspace: WorkspaceId,
        person: PersonId,
        roles: &[HeldRole],
    ) -> Result<AccessReply, ApiError> {
        if roles.len() > wire::HELD_MAX {
            return Err(invalid(wire::BAD_HELD));
        }
        let mut wanted: Vec<HeldRole> = Vec::with_capacity(roles.len());
        for h in roles {
            let until_ms = self.until(h.until_ms)?;
            if wanted.iter().any(|w| w.role == h.role) {
                return Err(invalid(wire::BAD_HELD));
            }
            wanted.push(HeldRole {
                role: h.role,
                until_ms,
            });
        }
        let w = self.role_manager(workspace)?;
        if !self.in_ws(&w, person) {
            return Err(invalid(wire::NOT_A_MEMBER_THERE));
        }
        let mine = self.position(&w, ME_ID);
        if person != ME_ID && self.position(&w, person) >= mine {
            return Err(forbidden(wire::PERSON_ABOVE));
        }
        let had: Vec<HeldRole> = self
            .access
            .held
            .get(&(w.id, person))
            .into_iter()
            .flatten()
            .filter(|h| live(h.until_ms, self.now_ms))
            .copied()
            .collect();
        let gives = wanted.iter().filter(|h| !had.contains(h)).map(|h| h.role);
        let takes = had
            .iter()
            .filter(|h| !wanted.iter().any(|x| x.role == h.role))
            .map(|h| h.role);
        let touched: Vec<RoleId> = gives.chain(takes).collect();
        for role in &touched {
            match self.roles_of(w.id).iter().find(|r| r.id == *role) {
                None => return Err(no_role()),
                Some(r) if r.is_base => return Err(invalid(wire::BASE_ROLE_FIXED)),
                Some(r) if r.position >= mine => return Err(forbidden(wire::ROLE_ABOVE)),
                Some(_) => {}
            }
        }
        let held = self.hold_roles(&w, person, wanted);
        if !touched.is_empty() && person == ME_ID {
            self.permissions_changed(w.id);
        }
        Ok(AccessReply::MemberRoles(MemberRoles {
            workspace: w.id,
            person,
            roles: held,
        }))
    }

    /// `person` holds `held` in `w` from now on, most senior first.
    fn hold_roles(
        &mut self,
        w: &Workspace,
        person: PersonId,
        mut held: Vec<HeldRole>,
    ) -> Vec<HeldRole> {
        let roles = self.roles_of(w.id);
        let position = |id: RoleId| roles.iter().find(|r| r.id == id).map_or(0, |r| r.position);
        held.sort_by_key(|h| (Reverse(position(h.role)), h.role));
        self.access.held.insert((w.id, person), held.clone());
        held
    }

    /// Tests (C32): `person` holds `workspace`'s Admin role from now on
    /// (as [`MockBackend::make_admin`] says).
    pub(in crate::mock_backend) fn hold_admin(&mut self, workspace: WorkspaceId, person: PersonId) {
        self.hold_default(workspace, person, 2);
    }

    /// Tests: `person` holds `workspace`'s Moderator role from now on (as
    /// [`MockBackend::make_moderator`] says).
    pub(in crate::mock_backend) fn hold_moderator(
        &mut self,
        workspace: WorkspaceId,
        person: PersonId,
    ) {
        self.hold_default(workspace, person, 1);
    }

    /// `person` holds `workspace`'s default role `which` (1 Moderator, 2
    /// Admin) from now on.
    fn hold_default(&mut self, workspace: WorkspaceId, person: PersonId, which: usize) {
        let Some(w) = self.workspaces.iter().find(|w| w.id == workspace).cloned() else {
            return;
        };
        self.access.ensure(&mut self.rng, &w);
        let Some(role) = self
            .access
            .defaults
            .get(&w.id)
            .and_then(|ids| ids.get(which))
            .copied()
        else {
            return;
        };
        let mut held = self
            .access
            .held
            .get(&(w.id, person))
            .cloned()
            .unwrap_or_default();
        if !held.iter().any(|h| h.role == role) {
            held.push(HeldRole {
                role,
                until_ms: None,
            });
            self.hold_roles(&w, person, held);
        }
    }

    /// A grant's role or person, if below the mock person: a role of the
    /// workspace, or a member.
    fn grantee(&self, w: &Workspace, to: Subject) -> Result<(), ApiError> {
        let mine = self.position(w, ME_ID);
        match to {
            Subject::Role(id) => {
                let role = self
                    .roles_of(w.id)
                    .iter()
                    .find(|r| r.id == id)
                    .ok_or_else(no_role)?;
                if role.position >= mine {
                    return Err(forbidden(wire::ROLE_ABOVE));
                }
            }
            Subject::Person(p) => {
                if !self.in_ws(w, p) {
                    return Err(invalid(wire::NOT_A_MEMBER_THERE));
                }
                if self.position(w, p) >= mine {
                    return Err(forbidden(wire::PERSON_ABOVE));
                }
            }
        }
        Ok(())
    }

    /// Refused unless the mock person may `capability` themself (the
    /// owner may share anything).
    fn their_own(&self, w: &Workspace, capability: &str) -> Result<(), ApiError> {
        if self.can(w, ME_ID, capability) {
            Ok(())
        } else {
            Err(forbidden(wire::NOT_YOURS_TO_SHARE))
        }
    }

    /// The server's `affecting`: a change to a role's grants or access may
    /// change everyone's permissions there; a person's, theirs. The mock
    /// person hears it when they are among them.
    pub(super) fn affecting(&mut self, workspace: WorkspaceId, who: Subject, changed: bool) {
        let me = match who {
            Subject::Role(_) => true,
            Subject::Person(p) => p == ME_ID,
        };
        if changed && me {
            self.permissions_changed(workspace);
        }
    }

    /// `access.grant`: the capability and end first, then who may, whom
    /// (below the mock person), and whether it is theirs to share.
    pub(super) fn grant(&mut self, grant: &WorkspaceGrant) -> Result<AccessReply, ApiError> {
        grant.check().map_err(invalid)?;
        let until_ms = self.until(grant.until_ms)?;
        let w = self.role_manager(grant.workspace)?;
        self.grantee(&w, grant.to)?;
        self.their_own(&w, &grant.capability)?;
        let value = WorkspaceGrant {
            workspace: w.id,
            capability: grant.capability.clone(),
            to: grant.to,
            until_ms,
        };
        self.access.grants.retain(|g| {
            !(g.workspace == w.id && g.capability == value.capability && g.to == value.to)
        });
        self.access.grants.push(value.clone());
        self.affecting(w.id, grant.to, true);
        Ok(AccessReply::Granted(value))
    }

    /// `access.revoke`: as granting; not granted, nothing changes.
    pub(super) fn revoke(
        &mut self,
        workspace: WorkspaceId,
        capability: &str,
        from: Subject,
    ) -> Result<AccessReply, ApiError> {
        if !CAPABILITIES.contains(&capability) {
            return Err(invalid(wire::UNKNOWN_CAPABILITY));
        }
        let w = self.role_manager(workspace)?;
        self.grantee(&w, from)?;
        self.their_own(&w, capability)?;
        let before = self.access.grants.len();
        self.access
            .grants
            .retain(|g| !(g.workspace == w.id && g.capability == capability && g.to == from));
        let was = self.access.grants.len() != before;
        self.affecting(w.id, from, was);
        Ok(AccessReply::Revoked(WorkspaceGrant {
            workspace: w.id,
            capability: capability.to_owned(),
            to: from,
            until_ms: None,
        }))
    }
}
