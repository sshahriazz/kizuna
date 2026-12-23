//! Access (C20): roles and grants (`roles`), a channel's access and mutes
//! (`channels`), bans, timeouts and automod (`moderation`), effective
//! permissions and rules screening (`screening`), as the server answers
//! them: the contract's rules and words, in the server's order
//! (`apps/kizuna/src/workspaces/{roles, role_grants, channel_access,
//! channel_mutes, moderation, automod, screening, permissions}.rs`).
//!
//! - **Roles:** each workspace starts with the server's three (Member, the
//!   base role everyone holds; Moderator; Admin) and their grants by its
//!   kind. The owner holds none and stands above them all; others hold
//!   what they are given (`set_member_roles`, [`MockBackend::make_admin`]).
//! - **Channel access:** a channel's list starts from its template (who
//!   posts there) or from its making (its maker manages it; a private
//!   one's first people post in it), and keeps what changes. The sidebar
//!   and sending still follow the template (C21's model); the lists answer
//!   the access commands and effective permissions.
//! - **Rules screening:** the mock person waits to agree in a workspace
//!   that screens (a community, unless turned off) they joined here, not
//!   one they own or were in from the start, until they agree, or it stops
//!   asking.
//! - **Pushes:** this connection hears only what the server tells every
//!   session of the mock person's: `access.permissions_changed` when a
//!   change may have changed what they may do. Everything else goes to the
//!   workspace's other members, or the person's other sessions, which the
//!   mock has none of.

use std::collections::{HashMap, HashSet};

use kizuna_contract_access::roles::OWNER_POSITION;
use kizuna_contract_conversation::{self as conversation, joining};

use super::MockBackend;
use super::directory::{forbidden, invalid};
use super::messaging::new_id;
use crate::backend::access::CAPABILITIES;
use crate::backend::{
    AccessCommand, AccessPush, AccessReply, ApiError, AutomodRules, Ban, ChannelAccessEntry,
    ChannelId, ChannelMute, ErrorCode, HeldRole, PersonId, Push, Role, RoleId, Subject, Timeout,
    Workspace, WorkspaceGrant, WorkspaceId, WorkspaceKind,
};
use crate::mock::ME_ID;

mod channels;
mod moderation;
mod roles;
mod screening;

/// The base role's grants in a team, and in a community (the server's
/// templates).
const TEAM_MEMBER: &[&str] = &[
    "manage_invites",
    "create_channels",
    "pin_messages",
    "mention_everyone",
];
const COMMUNITY_MEMBER: &[&str] = &["manage_invites"];
/// Moderator's grants.
const MODERATOR: &[&str] = &[
    "manage_messages",
    "pin_messages",
    "kick_members",
    "ban_members",
    "timeout_members",
    "view_audit_log",
];

/// What the mock server keeps of access.
#[derive(Debug, Clone, Default)]
pub(super) struct Access {
    /// Each workspace's roles (made when first needed), most senior first.
    roles: HashMap<WorkspaceId, Vec<Role>>,
    /// Each workspace's base role, Moderator and Admin, as made.
    defaults: HashMap<WorkspaceId, [RoleId; 3]>,
    /// The roles each person holds besides the base, most senior first.
    held: HashMap<(WorkspaceId, PersonId), Vec<HeldRole>>,
    grants: Vec<WorkspaceGrant>,
    /// Each channel's list, once read or changed.
    lists: HashMap<ChannelId, Vec<ChannelAccessEntry>>,
    /// Channels made here: their maker, and a private one's first people.
    made: HashMap<ChannelId, (PersonId, Option<Vec<PersonId>>)>,
    mutes: Vec<ChannelMute>,
    /// Bans, lifted ones kept (`lifted_at_ms`).
    bans: Vec<Ban>,
    timeouts: Vec<Timeout>,
    automod: HashMap<WorkspaceId, AutomodRules>,
    /// Rules screening as set: on, and the channel chosen.
    screening: HashMap<WorkspaceId, (bool, Option<ChannelId>)>,
    /// Where the mock person still has to agree to the rules.
    awaiting: HashSet<WorkspaceId>,
    /// When the mock person agreed to each workspace's rules.
    agreed: HashMap<WorkspaceId, i64>,
}

/// A private channel's first people: its maker, then those named, each
/// once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FirstPeople(Vec<PersonId>);

impl FirstPeople {
    /// How many.
    pub(super) fn count(&self) -> u32 {
        u32::try_from(self.0.len()).unwrap_or(u32::MAX)
    }
}

/// Whether something until `until_ms` (`None`: for good) is in force at
/// `now_ms`.
fn live(until_ms: Option<i64>, now_ms: i64) -> bool {
    until_ms.is_none_or(|until| until > now_ms)
}

/// The server's `NOT_FOUND` for a channel the mock person can't see.
fn no_channel() -> ApiError {
    ApiError::new(ErrorCode::NotFound, joining::NO_SUCH_CHANNEL)
}

/// Whether `w` screens new members unless told otherwise (a community).
fn screens_by_default(w: &Workspace) -> bool {
    w.kind == WorkspaceKind::Community
}

impl Access {
    /// `w`'s roles and their grants, the defaults the first time.
    fn ensure(&mut self, rng: &mut fastrand::Rng, w: &Workspace) {
        if self.roles.contains_key(&w.id) {
            return;
        }
        let ids: [RoleId; 3] = [new_id(rng), new_id(rng), new_id(rng)];
        let [base, moderator, admin] = ids;
        let role = |id, name: &str, colour, position, hoist, mentionable| Role {
            id,
            workspace: w.id,
            name: name.to_owned(),
            colour,
            position,
            is_base: position == 0,
            hoist,
            mentionable,
            member_count: 0,
        };
        self.roles.insert(
            w.id,
            vec![
                role(admin, "Admin", Some(0x00E5_484D), 2, true, false),
                role(moderator, "Moderator", Some(0x0030_A46C), 1, true, true),
                role(base, "Member", None, 0, false, false),
            ],
        );
        self.defaults.insert(w.id, ids);
        let member = match w.kind {
            WorkspaceKind::Team => TEAM_MEMBER,
            WorkspaceKind::Community => COMMUNITY_MEMBER,
        };
        for (role, caps) in [
            (base, member),
            (moderator, MODERATOR),
            (admin, &CAPABILITIES[..]),
        ] {
            for capability in caps {
                self.grants.push(WorkspaceGrant {
                    workspace: w.id,
                    capability: (*capability).to_owned(),
                    to: Subject::Role(role),
                    until_ms: None,
                });
            }
        }
    }

    /// A channel made: its maker manages it; a private one's first people
    /// post in it.
    pub(super) fn made(
        &mut self,
        channel: ChannelId,
        maker: PersonId,
        people: Option<FirstPeople>,
    ) {
        self.made.insert(channel, (maker, people.map(|p| p.0)));
    }

    /// The people on a channel's list by name (as made, until changed),
    /// for a private channel's details.
    pub(super) fn people_in(&self, channel: ChannelId) -> Vec<PersonId> {
        match self.lists.get(&channel) {
            Some(list) => list.iter().filter_map(|e| e.who.person()).collect(),
            None => self
                .made
                .get(&channel)
                .and_then(|(_, people)| people.clone())
                .unwrap_or_default(),
        }
    }

    /// The mock person joined `w`: while it screens (and they don't own
    /// it), they wait to agree to its rules, as the join's transaction
    /// asks on the server.
    pub(super) fn joined(&mut self, w: &Workspace) {
        self.agreed.remove(&w.id);
        let enabled = self
            .screening
            .get(&w.id)
            .map_or_else(|| screens_by_default(w), |(on, _)| *on);
        if enabled && w.owner_id != ME_ID {
            self.awaiting.insert(w.id);
        }
    }

    /// The mock person left `w`: their agreement goes with them (joining
    /// again asks again).
    pub(super) fn left(&mut self, w: &Workspace) {
        self.agreed.remove(&w.id);
        self.awaiting.remove(&w.id);
    }
}

impl MockBackend {
    /// The answer to an access command, as the server gives it.
    pub(super) fn serve_access(
        &mut self,
        command: &AccessCommand,
    ) -> Result<AccessReply, ApiError> {
        use AccessCommand as C;
        match command {
            C::FetchRoles { workspace } => self.fetch_roles(*workspace),
            C::CreateRole(draft) => self.create_role(draft),
            C::UpdateRole(change) => self.update_role(change),
            C::ReorderRoles { workspace, order } => self.reorder_roles(*workspace, order),
            C::DeleteRole { role } => self.delete_role(*role),
            C::SetMemberRoles {
                workspace,
                person,
                roles,
            } => self.set_member_roles(*workspace, *person, roles),
            C::Grant(grant) => self.grant(grant),
            C::Revoke {
                workspace,
                capability,
                from,
            } => self.revoke(*workspace, capability, *from),
            C::SetChannelAccess {
                channel,
                to,
                level,
                until_ms,
            } => self.set_channel_access(*channel, *to, Some(*level), *until_ms),
            C::AddToChannel {
                channel,
                person,
                level,
            } => self.add_to_channel(*channel, *person, *level),
            C::RemoveChannelAccess { channel, from } => {
                self.set_channel_access(*channel, *from, None, None)
            }
            C::FetchChannelAccess { channel } => self.fetch_channel_access(*channel),
            C::MuteMember {
                channel,
                person,
                duration,
                reason,
            } => self.mute_member(*channel, *person, Some(duration.ms()), reason),
            C::UnmuteMember { channel, person } => self.mute_member(*channel, *person, None, ""),
            C::BanMember {
                workspace,
                person,
                reason,
                delete_messages: _,
            } => self.ban_member(*workspace, *person, reason),
            C::UnbanMember { workspace, person } => self.unban_member(*workspace, *person),
            C::TimeoutMember {
                workspace,
                person,
                duration,
                reason,
            } => self.timeout_member(*workspace, *person, Some(duration.ms()), reason),
            C::EndTimeout { workspace, person } => {
                self.timeout_member(*workspace, *person, None, "")
            }
            C::FetchBans(query) => self.fetch_bans(query),
            C::FetchAutomodRules { workspace } => self.fetch_automod_rules(*workspace),
            C::UpdateAutomod(change) => self.update_automod(change),
            C::FetchEffectivePermissions { workspace } => self.effective_permissions(*workspace),
            C::FetchRulesScreening { workspace } => self.fetch_rules_screening(*workspace),
            C::UpdateRulesScreening(change) => self.update_rules_screening(change),
            C::AgreeToRules { workspace } => self.agree_to_rules(*workspace),
        }
    }

    /// One of the mock person's workspaces, its roles made the first time;
    /// or `FORBIDDEN` with `refusal`.
    fn access_ws(&mut self, workspace: WorkspaceId, refusal: &str) -> Result<Workspace, ApiError> {
        let w = self
            .workspaces
            .iter()
            .find(|w| w.id == workspace)
            .cloned()
            .ok_or_else(|| forbidden(refusal))?;
        self.access.ensure(&mut self.rng, &w);
        Ok(w)
    }

    /// As the server's `standing`: a member, or `FORBIDDEN`.
    fn member_here(&mut self, workspace: WorkspaceId) -> Result<Workspace, ApiError> {
        self.access_ws(workspace, kizuna_contract_access::NOT_A_MEMBER)
    }

    /// Whether `person` may manage `workspace` (one of the mock person's):
    /// its owner, or someone granted `manage_workspace` (its Admins).
    pub(super) fn manages(&mut self, workspace: WorkspaceId, person: PersonId) -> bool {
        self.member_here(workspace)
            .is_ok_and(|w| self.can(&w, person, "manage_workspace"))
    }

    /// Whether `person` may manage `w` now, by what is set so far (its
    /// owner, or an Admin): messaging's checks.
    pub(super) fn manages_now(&self, w: &Workspace, person: PersonId) -> bool {
        self.can(w, person, "manage_workspace")
    }

    /// Whether `person` may read `w`'s audit log now (`view_audit_log`:
    /// its owner, or a role or person granted it; C25).
    pub(super) fn views_audit_log(&self, w: &Workspace, person: PersonId) -> bool {
        self.can(w, person, "view_audit_log")
    }

    /// Whether `person` is in `w` (the mock person is in each of theirs).
    fn in_ws(&self, w: &Workspace, person: PersonId) -> bool {
        person == ME_ID || self.is_member(w.id, person)
    }

    /// The roles `person` holds in `w` now, the base role first.
    fn held_now(&self, w: &Workspace, person: PersonId) -> Vec<RoleId> {
        let base = self.access.defaults.get(&w.id).map(|[base, ..]| *base);
        base.filter(|_| self.in_ws(w, person))
            .into_iter()
            .chain(
                self.access
                    .held
                    .get(&(w.id, person))
                    .into_iter()
                    .flatten()
                    .filter(|h| live(h.until_ms, self.now_ms))
                    .map(|h| h.role),
            )
            .collect()
    }

    /// `person`'s position in `w`: the owner's above every role; else
    /// their most senior role's (0: the base role's, or none).
    fn position(&self, w: &Workspace, person: PersonId) -> i32 {
        if w.owner_id == person {
            return OWNER_POSITION;
        }
        let held = self.held_now(w, person);
        self.roles_of(w.id)
            .iter()
            .filter(|r| held.contains(&r.id))
            .map(|r| r.position)
            .max()
            .unwrap_or(0)
    }

    /// `w`'s roles as kept (most senior first).
    fn roles_of(&self, workspace: WorkspaceId) -> &[Role] {
        self.access.roles.get(&workspace).map_or(&[], Vec::as_slice)
    }

    /// `w`'s roles made the first time, so its grants are there to read
    /// (`directory.fetch_members`' capability filter).
    pub(super) fn ready_grants(&mut self, w: &Workspace) {
        self.access.ensure(&mut self.rng, w);
    }

    /// Whether `person` may `capability` in `w`: the owner anything; other
    /// members what they or their roles are granted, unless timed out.
    pub(super) fn can(&self, w: &Workspace, person: PersonId, capability: &str) -> bool {
        if w.owner_id == person {
            return true;
        }
        if !self.in_ws(w, person) || self.timed_out(w.id, person).is_some() {
            return false;
        }
        let held = self.held_now(w, person);
        self.access.grants.iter().any(|g| {
            g.workspace == w.id
                && g.capability == capability
                && live(g.until_ms, self.now_ms)
                && match g.to {
                    Subject::Person(p) => p == person,
                    Subject::Role(r) => held.contains(&r),
                }
        })
    }

    /// When `person`'s timeout in `workspace` ends, if they are timed out.
    fn timed_out(&self, workspace: WorkspaceId, person: PersonId) -> Option<i64> {
        self.access
            .timeouts
            .iter()
            .find(|t| t.workspace == workspace && t.person == person)
            .and_then(|t| t.until_ms)
            .filter(|until| *until > self.now_ms)
    }

    /// The mock person may manage `workspace`'s roles, or the refusal.
    fn role_manager(&mut self, workspace: WorkspaceId) -> Result<Workspace, ApiError> {
        let w = self.member_here(workspace)?;
        if self.can(&w, ME_ID, "manage_roles") {
            Ok(w)
        } else {
            Err(forbidden(kizuna_contract_access::roles::NO_MANAGE_ROLES))
        }
    }

    /// The server's hint to every session of the mock person's that what
    /// they may do in `workspace` may have changed.
    fn permissions_changed(&mut self, workspace: WorkspaceId) {
        self.fresh
            .push(Push::Access(AccessPush::PermissionsChanged { workspace }));
    }

    /// A private channel's first people: the mock person and the members
    /// of `w` named, each once, at most
    /// [`conversation::PRIVATE_MEMBERS_MAX`] besides them.
    pub(super) fn first_people(
        &self,
        w: &Workspace,
        named: &[PersonId],
    ) -> Result<FirstPeople, ApiError> {
        let mut people = vec![ME_ID];
        for p in named {
            if !people.contains(p) {
                people.push(*p);
            }
        }
        if people.len() > conversation::PRIVATE_MEMBERS_MAX + 1
            || people.iter().any(|p| !self.in_ws(w, *p))
        {
            return Err(invalid(conversation::BAD_PRIVATE_MEMBERS));
        }
        Ok(FirstPeople(people))
    }
}
