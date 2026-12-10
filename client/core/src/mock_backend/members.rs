//! Members (C19): changing a workspace, its rail order, who is in it,
//! leaving and kicking, and personal invites, as the server answers (the
//! contract's rules and words).
//!
//! The mock keeps no member lists: a workspace's members are the mock
//! person and, after them, as many of the other mock people as its member
//! count says, in [`PEOPLE`]'s order.

use kizuna_contract_directory as directory;

use super::MockBackend;
use super::directory::{forbidden, invalid, is_admin};
use crate::backend::{
    ApiError, Departure, DirectoryReply, InvitesSent, Member, MemberGroup, MemberLeft, MemberPage,
    MemberQuery, PersonId, PersonalInvite, Workspace, WorkspaceChange, WorkspaceId, WorkspaceKind,
    WorkspaceVisibility,
};
use crate::mock::{ME, ME_ID, PEOPLE, Person, person_id};

/// The personal invites the mock person sent, and those sent to them.
#[derive(Debug, Clone, Default)]
pub(super) struct Invitations {
    /// Who was invited where (personal invites, not yet used).
    sent: Vec<(WorkspaceId, PersonId)>,
    /// Invites to the mock person, newest first.
    mine: Vec<PersonalInvite>,
}

impl MockBackend {
    /// The mock people in `w` (the mock person first).
    fn members_of(&self, w: &Workspace) -> Vec<&'static Person> {
        let others = usize::try_from(w.member_count.saturating_sub(1)).unwrap_or(usize::MAX);
        PEOPLE
            .iter()
            .filter(|p| p.id == ME)
            .chain(PEOPLE.iter().filter(|p| p.id != ME).take(others))
            .collect()
    }

    /// The ids of the mock people in `w` (the mock person first).
    pub(super) fn member_ids(&self, w: &Workspace) -> Vec<PersonId> {
        self.members_of(w)
            .into_iter()
            .map(|p| person_id(p.id))
            .collect()
    }

    /// Whether `person` shares a workspace with the mock person (whom they
    /// may message: 9.1).
    pub(super) fn shares_a_workspace(&self, person: PersonId) -> bool {
        self.workspaces
            .iter()
            .any(|w| self.members_of(w).iter().any(|p| person_id(p.id) == person))
    }

    /// `person` is a member of `workspace` (one of the mock person's).
    pub(super) fn is_member(&self, workspace: WorkspaceId, person: PersonId) -> bool {
        self.mine(workspace)
            .is_ok_and(|w| self.members_of(w).iter().any(|p| person_id(p.id) == person))
    }

    /// `person` holds a personal invite to `workspace`.
    pub(super) fn invited(&self, workspace: WorkspaceId, person: PersonId) -> bool {
        self.invitations.sent.contains(&(workspace, person))
    }

    /// One of the mock person's workspaces, or the server's refusal.
    fn mine(&self, workspace: WorkspaceId) -> Result<&Workspace, ApiError> {
        self.workspaces
            .iter()
            .find(|w| w.id == workspace)
            .ok_or_else(|| forbidden(directory::NOT_A_MEMBER))
    }

    /// `directory.update_workspace`: the owner's (the mock person is an
    /// admin only where they are the owner).
    pub(super) fn update_workspace(
        &mut self,
        change: &WorkspaceChange,
    ) -> Result<DirectoryReply, ApiError> {
        let w = self.mine(change.workspace)?;
        if !is_admin(w) {
            return Err(forbidden(directory::NO_MANAGE));
        }
        change.check().map_err(invalid)?;
        if w.kind == WorkspaceKind::Team && change.visibility == Some(WorkspaceVisibility::Public) {
            return Err(invalid(directory::discover::TEAMS_ARE_PRIVATE));
        }
        let w = self
            .workspaces
            .iter_mut()
            .find(|w| w.id == change.workspace)
            .ok_or_else(|| forbidden(directory::NOT_A_MEMBER))?;
        if let Some(name) = &change.name {
            w.name = directory::workspace_name(name).map_err(invalid)?;
        }
        if let Some(description) = &change.description {
            w.about.description = directory::workspace_description(description).map_err(invalid)?;
        }
        if let Some(colour) = change.icon_colour {
            w.about.icon_colour = colour;
        }
        if let Some(visibility) = change.visibility {
            w.visibility = visibility;
        }
        if let Some(category) = change.category {
            w.about.category = category;
        }
        if let Some(language) = &change.language {
            w.about.language = directory::category::language_tag(language).map_err(invalid)?;
        }
        Ok(DirectoryReply::WorkspaceUpdated(w.clone()))
    }

    /// `directory.transfer_ownership`: the owner, to another member.
    pub(super) fn transfer_ownership(
        &mut self,
        workspace: WorkspaceId,
        to: PersonId,
    ) -> Result<DirectoryReply, ApiError> {
        if !is_admin(self.mine(workspace)?) {
            return Err(forbidden(directory::OWNER_ONLY));
        }
        if to == ME_ID {
            return Err(invalid(directory::TRANSFER_TO_YOURSELF));
        }
        if !self.is_member(workspace, to) {
            return Err(invalid(directory::TRANSFER_TO_ADMIN));
        }
        let w = self
            .workspaces
            .iter_mut()
            .find(|w| w.id == workspace)
            .ok_or_else(|| forbidden(directory::NOT_A_MEMBER))?;
        w.owner_id = to;
        Ok(DirectoryReply::WorkspaceUpdated(w.clone()))
    }

    /// `directory.reorder_workspaces`: those named, as named (ones the
    /// mock person isn't in ignored), then the rest as they were.
    pub(super) fn reorder_workspaces(
        &mut self,
        order: &[WorkspaceId],
    ) -> Result<DirectoryReply, ApiError> {
        if order.len() > directory::REORDER_MAX {
            return Err(invalid(directory::TOO_MANY_WORKSPACES));
        }
        let twice = order
            .iter()
            .enumerate()
            .any(|(i, id)| order.get(..i).is_some_and(|before| before.contains(id)));
        if twice {
            return Err(invalid(directory::NAMED_TWICE));
        }
        let mut rest = std::mem::take(&mut self.workspaces);
        for id in order {
            if let Some(at) = rest.iter().position(|w| w.id == *id) {
                self.workspaces.push(rest.remove(at));
            }
        }
        self.workspaces.extend(rest);
        Ok(DirectoryReply::WorkspaceOrder(
            self.workspaces.iter().map(|w| w.id).collect(),
        ))
    }

    /// `directory.leave_workspace`: not the owner; gone already answers
    /// the same, with no members counted.
    pub(super) fn leave_workspace(
        &mut self,
        workspace: WorkspaceId,
    ) -> Result<DirectoryReply, ApiError> {
        let member_count = match self.workspaces.iter().position(|w| w.id == workspace) {
            None => 0,
            Some(at) => {
                if self.workspaces.get(at).is_some_and(is_admin) {
                    return Err(forbidden(directory::OWNER_STAYS));
                }
                let w = self.workspaces.remove(at);
                self.channels.remove(&w.id);
                w.member_count.saturating_sub(1)
            }
        };
        Ok(DirectoryReply::Left(MemberLeft {
            workspace,
            person: ME_ID,
            departure: Departure::Left,
            reason: String::new(),
            member_count,
        }))
    }

    /// `directory.kick_member`: an admin's, never the owner or oneself.
    pub(super) fn kick_member(
        &mut self,
        workspace: WorkspaceId,
        person: PersonId,
        reason: &str,
    ) -> Result<DirectoryReply, ApiError> {
        let w = self.mine(workspace)?;
        if person == ME_ID {
            return Err(invalid(directory::KICK_YOURSELF));
        }
        if reason.chars().count() > directory::REASON_MAX {
            return Err(invalid(directory::REASON_TOO_LONG));
        }
        if !is_admin(w) {
            return Err(forbidden(directory::NO_KICK));
        }
        if w.owner_id == person {
            return Err(forbidden(directory::OWNER_NOT_KICKED));
        }
        let was_member = self.is_member(workspace, person);
        let w = self
            .workspaces
            .iter_mut()
            .find(|w| w.id == workspace)
            .ok_or_else(|| forbidden(directory::NOT_A_MEMBER))?;
        if was_member {
            w.member_count = w.member_count.saturating_sub(1);
        }
        Ok(DirectoryReply::Left(MemberLeft {
            workspace,
            person,
            departure: Departure::Kicked,
            reason: reason.trim().to_owned(),
            member_count: if was_member { w.member_count } else { 0 },
        }))
    }

    /// `directory.fetch_members`: by name (the start of the name, of a
    /// word in it, or of the username), a page at a time; grouped, everyone
    /// is in "Members" (the mock has no hoisted roles).
    pub(super) fn fetch_members(&self, asked: &MemberQuery) -> Result<DirectoryReply, ApiError> {
        let w = self.mine(asked.workspace)?;
        if asked.query.trim().chars().count() > directory::MEMBER_QUERY_MAX {
            return Err(invalid(directory::QUERY_TOO_LONG));
        }
        if asked.people.len() > usize::try_from(directory::MEMBERS_PAGE_MAX).unwrap_or(0) {
            return Err(invalid(directory::TOO_MANY_MEMBERS));
        }
        let q = asked.query.trim().to_lowercase();
        let mut matches: Vec<&Person> = self
            .members_of(w)
            .into_iter()
            .filter(|p| asked.people.is_empty() || asked.people.contains(&person_id(p.id)))
            .filter(|p| {
                let name = p.name.to_lowercase();
                q.is_empty()
                    || p.username.starts_with(&q)
                    || name.split_whitespace().any(|word| word.starts_with(&q))
            })
            .collect();
        matches.sort_by_key(|p| (p.name.to_lowercase(), person_id(p.id)));
        let total = u32::try_from(matches.len()).unwrap_or(u32::MAX);
        let limit = match asked.limit {
            0 => directory::MEMBERS_PAGE_DEFAULT,
            n => n.min(directory::MEMBERS_PAGE_MAX),
        };
        let members = matches
            .into_iter()
            .skip(usize::try_from(asked.offset).unwrap_or(usize::MAX))
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .map(|p| Member {
                person: person_id(p.id),
                username: p.username.to_owned(),
                display_name: p.name.to_owned(),
                nickname: String::new(),
                joined_at_ms: w.joined_at_ms,
                roles: Vec::new(),
                group: None,
                timed_out_until_ms: None,
                awaiting_rules: false,
                rules_agreed_at_ms: None,
            })
            .collect();
        let groups = if asked.by_group && total > 0 {
            vec![MemberGroup { role: None, total }]
        } else {
            Vec::new()
        };
        Ok(DirectoryReply::Members(MemberPage {
            members,
            total,
            groups,
        }))
    }

    /// `directory.invite_members`: an admin's; each person named once,
    /// sorted by what became of them.
    pub(super) fn invite_members(
        &mut self,
        workspace: WorkspaceId,
        people: &[PersonId],
    ) -> Result<DirectoryReply, ApiError> {
        if !is_admin(self.mine(workspace)?) {
            return Err(forbidden(directory::NO_INVITES));
        }
        let mut named: Vec<PersonId> = Vec::new();
        for p in people {
            if !named.contains(p) {
                named.push(*p);
            }
        }
        if named.is_empty() || named.len() > directory::INVITE_MEMBERS_MAX {
            return Err(invalid(directory::BAD_INVITEES));
        }
        let mut sent = InvitesSent::default();
        for person in named {
            if self.is_member(workspace, person) {
                sent.members.push(person);
            } else if self.invited(workspace, person) {
                sent.invited_before.push(person);
            } else if crate::mock::person_with_id(person).is_none() {
                sent.not_invited.push(person);
            } else {
                self.invitations.sent.push((workspace, person));
                sent.invited.push(person);
            }
        }
        Ok(DirectoryReply::InvitesSent(sent))
    }

    /// The invites to the mock person.
    pub(super) fn my_invites(&self) -> DirectoryReply {
        DirectoryReply::MyInvites(self.invitations.mine.clone())
    }

    /// `directory.decline_invite`: it stops working; one gone already is
    /// fine. The answer is what's left.
    pub(super) fn decline_invite(&mut self, code: &str) -> DirectoryReply {
        let code = code.replace('-', "").to_uppercase();
        self.invitations.mine.retain(|i| i.code != code);
        self.my_invites()
    }

    /// Tests: someone invites the mock person (`directory.invite_received`
    /// is pushed with the next answer).
    pub fn invite_me(&mut self, invite: PersonalInvite) {
        self.invitations.mine.insert(0, invite.clone());
        self.fresh
            .push(crate::backend::Push::InviteReceived(invite));
    }
}
