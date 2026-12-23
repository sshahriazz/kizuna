//! Access's commands, replies and events (C20): roles and what they may
//! do, a channel's access and mutes, bans, timeouts and automod, effective
//! permissions, and rules screening.

use super::{Command, Reply};
use crate::backend::{
    AccessLevel, AutomodChange, AutomodRules, Ban, Bans, BansQuery, ChannelAccess,
    ChannelAccessChange, ChannelId, ChannelMute, DeleteWindow, EffectivePermissions, HeldRole,
    MemberRoles, MuteFor, PersonId, Role, RoleChange, RoleDeleted, RoleDraft, RoleId, Roles,
    RulesScreening, ScreeningChange, Subject, Timeout, TimeoutFor, WorkspaceGrant, WorkspaceId,
};

/// What the app asks access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessCommand {
    /// A workspace's roles, what each may do, and where the person stands
    /// (`access.fetch_roles`, slices 4.1, 10.1; a member).
    FetchRoles { workspace: WorkspaceId },
    /// Make a role just above the base role (`access.create_role`; needs
    /// `manage_roles` and a role of one's own above it).
    CreateRole(RoleDraft),
    /// Change a role below the person's (`access.update_role`).
    UpdateRole(RoleChange),
    /// Every role but the base, most senior first (`access.reorder_roles`;
    /// those at or above the person's stay first).
    ReorderRoles {
        workspace: WorkspaceId,
        order: Vec<RoleId>,
    },
    /// Delete a role below the person's (`access.delete_role`): its
    /// holders, grants and channel access go with it.
    DeleteRole { role: RoleId },
    /// The roles `person` holds besides the base, whole
    /// (`access.set_member_roles`).
    SetMemberRoles {
        workspace: WorkspaceId,
        person: PersonId,
        roles: Vec<HeldRole>,
    },
    /// Allow a role or a person something, for good or until a time
    /// (`access.grant`; only what the person may do themself).
    Grant(WorkspaceGrant),
    /// Take it back (`access.revoke`).
    Revoke {
        workspace: WorkspaceId,
        capability: String,
        from: Subject,
    },
    /// Put a role or a person on a channel's list at a level, or change
    /// theirs (`access.set_channel_access`, slices 5.2, 10.2; its
    /// managers).
    SetChannelAccess {
        channel: ChannelId,
        to: Subject,
        level: AccessLevel,
        /// Unix ms; `None`: for good.
        until_ms: Option<i64>,
    },
    /// Add a person to a channel at a level (`access.set_channel_access`,
    /// only adding: someone on its list already keeps their level; its
    /// managers).
    AddToChannel {
        channel: ChannelId,
        person: PersonId,
        level: AccessLevel,
    },
    /// Take a role or a person off a channel's list
    /// (`access.remove_channel_access`).
    RemoveChannelAccess { channel: ChannelId, from: Subject },
    /// A channel's list and mutes (`access.fetch_channel_access`; its
    /// managers and moderators).
    FetchChannelAccess { channel: ChannelId },
    /// Mute someone below the person in a channel
    /// (`access.mute_member`).
    MuteMember {
        channel: ChannelId,
        person: PersonId,
        duration: MuteFor,
        reason: String,
    },
    /// End a mute (`access.unmute_member`).
    UnmuteMember {
        channel: ChannelId,
        person: PersonId,
    },
    /// Ban someone below the person, member or not (`access.ban_member`,
    /// slice 10.4).
    BanMember {
        workspace: WorkspaceId,
        person: PersonId,
        reason: String,
        delete_messages: DeleteWindow,
    },
    /// Lift a ban (`access.unban_member`).
    UnbanMember {
        workspace: WorkspaceId,
        person: PersonId,
    },
    /// Time a member below the person out (`access.timeout_member`).
    TimeoutMember {
        workspace: WorkspaceId,
        person: PersonId,
        duration: TimeoutFor,
        reason: String,
    },
    /// End a timeout (`access.end_timeout`).
    EndTimeout {
        workspace: WorkspaceId,
        person: PersonId,
    },
    /// A page of the bans in force, and the timeouts
    /// (`access.fetch_bans`; `ban_members`).
    FetchBans(BansQuery),
    /// Automod's rules (`access.fetch_automod_rules`; moderators).
    FetchAutomodRules { workspace: WorkspaceId },
    /// Change them (`access.update_automod`; `manage_workspace`).
    UpdateAutomod(AutomodChange),
    /// What the person may do there, and why not
    /// (`access.fetch_effective_permissions`, slice 10.3; a member).
    FetchEffectivePermissions { workspace: WorkspaceId },
    /// Rules screening as the person sees it
    /// (`access.fetch_rules_screening`, slice 10.6; a member).
    FetchRulesScreening { workspace: WorkspaceId },
    /// Change it (`access.update_rules_screening`; `manage_workspace`).
    UpdateRulesScreening(ScreeningChange),
    /// Agree to the rules (`access.agree_to_rules`).
    AgreeToRules { workspace: WorkspaceId },
}

/// Access's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessReply {
    /// The roles ([`AccessCommand::FetchRoles`], `ReorderRoles`).
    Roles(Roles),
    /// The role made or changed ([`AccessCommand::CreateRole`],
    /// `UpdateRole`).
    Role(Role),
    /// The role deleted ([`AccessCommand::DeleteRole`]).
    RoleDeleted(RoleDeleted),
    /// What the person holds now ([`AccessCommand::SetMemberRoles`]).
    MemberRoles(MemberRoles),
    /// The grant now ([`AccessCommand::Grant`]).
    Granted(WorkspaceGrant),
    /// The grant taken back ([`AccessCommand::Revoke`]).
    Revoked(WorkspaceGrant),
    /// The channel's access for them now
    /// ([`AccessCommand::SetChannelAccess`], `RemoveChannelAccess`).
    ChannelAccessChanged(ChannelAccessChange),
    /// The list ([`AccessCommand::FetchChannelAccess`]).
    ChannelAccess(ChannelAccess),
    /// The mute now ([`AccessCommand::MuteMember`], `UnmuteMember`).
    Mute(ChannelMute),
    /// The ban now ([`AccessCommand::BanMember`], `UnbanMember`).
    Ban(Ban),
    /// The timeout now ([`AccessCommand::TimeoutMember`], `EndTimeout`).
    Timeout(Timeout),
    /// A page of bans ([`AccessCommand::FetchBans`]).
    Bans(Bans),
    /// Automod's rules ([`AccessCommand::FetchAutomodRules`],
    /// `UpdateAutomod`).
    Automod(AutomodRules),
    /// What the person may do
    /// ([`AccessCommand::FetchEffectivePermissions`]).
    Permissions(EffectivePermissions),
    /// Rules screening ([`AccessCommand::FetchRulesScreening`],
    /// `UpdateRulesScreening`, `AgreeToRules`).
    Screening(RulesScreening),
}

/// What access pushes ([`crate::backend::Push::Access`]): to the
/// workspace's members, or the person's other sessions (the asking
/// connection has the reply instead).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessPush {
    /// A role was made (`access.role_created`).
    RoleCreated(Role),
    /// A role changed, or moved (`access.role_updated`).
    RoleUpdated(Role),
    /// A role was deleted (`access.role_deleted`).
    RoleDeleted(RoleDeleted),
    /// Someone was given a role: what they hold now
    /// (`access.role_assigned`).
    RoleAssigned(MemberRoles),
    /// Someone lost a role: what they hold now (`access.role_unassigned`).
    RoleUnassigned(MemberRoles),
    /// A role or a person was allowed something (`access.grant_set`).
    GrantSet(WorkspaceGrant),
    /// Taken back (`access.grant_removed`).
    GrantRemoved(WorkspaceGrant),
    /// A channel's access for a role or a person changed (a person's, to
    /// them; `access.channel_access_set`).
    ChannelAccessSet(ChannelAccessChange),
    /// Taken off a channel's list (`access.channel_access_removed`).
    ChannelAccessRemoved(ChannelAccessChange),
    /// Someone was muted in a channel (they hear it too;
    /// `access.member_muted`).
    MemberMuted(ChannelMute),
    /// A mute ended (`access.member_unmuted`).
    MemberUnmuted(ChannelMute),
    /// Someone was banned (`access.member_banned`; the banned hear
    /// `directory.member_left`).
    MemberBanned(Ban),
    /// A ban was lifted (`access.member_unbanned`).
    MemberUnbanned(Ban),
    /// Someone was timed out (they hear it too;
    /// `access.member_timed_out`).
    MemberTimedOut(Timeout),
    /// A timeout ended early (`access.timeout_ended`).
    TimeoutEnded(Timeout),
    /// Automod's rules changed (`access.automod_updated`).
    AutomodUpdated(AutomodRules),
    /// Rules screening changed (`access.rules_screening_updated`).
    RulesScreeningUpdated(RulesScreening),
    /// What the person may do in `workspace` may have changed: fetch it
    /// again (`access.permissions_changed`, a hint).
    PermissionsChanged { workspace: WorkspaceId },
}

impl AccessPush {
    /// The workspace it is about.
    #[must_use]
    pub fn workspace(&self) -> WorkspaceId {
        match self {
            Self::RoleCreated(r) | Self::RoleUpdated(r) => r.workspace,
            Self::RoleDeleted(d) => d.workspace,
            Self::RoleAssigned(m) | Self::RoleUnassigned(m) => m.workspace,
            Self::GrantSet(g) | Self::GrantRemoved(g) => g.workspace,
            Self::ChannelAccessSet(c) | Self::ChannelAccessRemoved(c) => c.workspace,
            Self::MemberMuted(m) | Self::MemberUnmuted(m) => m.workspace,
            Self::MemberBanned(b) | Self::MemberUnbanned(b) => b.workspace,
            Self::MemberTimedOut(t) | Self::TimeoutEnded(t) => t.workspace,
            Self::AutomodUpdated(a) => a.workspace,
            Self::RulesScreeningUpdated(s) => s.workspace,
            Self::PermissionsChanged { workspace } => *workspace,
        }
    }
}

impl From<AccessCommand> for Command {
    fn from(command: AccessCommand) -> Self {
        Self::Access(command)
    }
}

impl From<AccessReply> for Reply {
    fn from(reply: AccessReply) -> Self {
        Self::Access(reply)
    }
}
