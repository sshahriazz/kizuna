//! Access's commands (C20), built here as the rest of `requests`.

use kizuna_client_core::backend::{
    AccessCommand, AccessLevel, AutomodChange, BansQuery, ChannelId, Command, DeleteWindow,
    HeldRole, MuteFor, PersonId, RoleChange, RoleDraft, RoleId, ScreeningChange, Subject,
    TimeoutFor, WorkspaceGrant, WorkspaceId,
};

fn access(command: AccessCommand) -> Command {
    Command::Access(command)
}

/// `access.fetch_roles`.
pub(crate) fn fetch_roles(workspace: WorkspaceId) -> Command {
    access(AccessCommand::FetchRoles { workspace })
}

/// `access.create_role` (checked).
pub(crate) fn create_role(draft: RoleDraft) -> Command {
    access(AccessCommand::CreateRole(draft))
}

/// `access.update_role` (checked).
pub(crate) fn update_role(change: RoleChange) -> Command {
    access(AccessCommand::UpdateRole(change))
}

/// `access.reorder_roles` (each once).
pub(crate) fn reorder_roles(workspace: WorkspaceId, order: Vec<RoleId>) -> Command {
    access(AccessCommand::ReorderRoles { workspace, order })
}

/// `access.delete_role`.
pub(crate) fn delete_role(role: RoleId) -> Command {
    access(AccessCommand::DeleteRole { role })
}

/// `access.set_member_roles` (checked).
pub(crate) fn set_member_roles(
    workspace: WorkspaceId,
    person: PersonId,
    roles: Vec<HeldRole>,
) -> Command {
    access(AccessCommand::SetMemberRoles {
        workspace,
        person,
        roles,
    })
}

/// `access.grant` (a capability the contract knows).
pub(crate) fn grant(grant: WorkspaceGrant) -> Command {
    access(AccessCommand::Grant(grant))
}

/// `access.revoke`.
pub(crate) fn revoke(workspace: WorkspaceId, capability: String, from: Subject) -> Command {
    access(AccessCommand::Revoke {
        workspace,
        capability,
        from,
    })
}

/// `access.set_channel_access`.
pub(crate) fn set_channel_access(
    channel: ChannelId,
    to: Subject,
    level: AccessLevel,
    until_ms: Option<i64>,
) -> Command {
    access(AccessCommand::SetChannelAccess {
        channel,
        to,
        level,
        until_ms,
    })
}

/// `access.set_channel_access`, only adding.
pub(crate) fn add_to_channel(channel: ChannelId, person: PersonId, level: AccessLevel) -> Command {
    access(AccessCommand::AddToChannel {
        channel,
        person,
        level,
    })
}

/// `access.remove_channel_access`.
pub(crate) fn remove_channel_access(channel: ChannelId, from: Subject) -> Command {
    access(AccessCommand::RemoveChannelAccess { channel, from })
}

/// `access.fetch_channel_access`.
pub(crate) fn fetch_channel_access(channel: ChannelId) -> Command {
    access(AccessCommand::FetchChannelAccess { channel })
}

/// `access.mute_member` (the reason checked).
pub(crate) fn mute_member(
    channel: ChannelId,
    person: PersonId,
    duration: MuteFor,
    reason: String,
) -> Command {
    access(AccessCommand::MuteMember {
        channel,
        person,
        duration,
        reason,
    })
}

/// `access.unmute_member`.
pub(crate) fn unmute_member(channel: ChannelId, person: PersonId) -> Command {
    access(AccessCommand::UnmuteMember { channel, person })
}

/// `access.ban_member` (the reason checked).
pub(crate) fn ban_member(
    workspace: WorkspaceId,
    person: PersonId,
    reason: String,
    delete_messages: DeleteWindow,
) -> Command {
    access(AccessCommand::BanMember {
        workspace,
        person,
        reason,
        delete_messages,
    })
}

/// `access.unban_member`.
pub(crate) fn unban_member(workspace: WorkspaceId, person: PersonId) -> Command {
    access(AccessCommand::UnbanMember { workspace, person })
}

/// `access.timeout_member` (the reason checked).
pub(crate) fn timeout_member(
    workspace: WorkspaceId,
    person: PersonId,
    duration: TimeoutFor,
    reason: String,
) -> Command {
    access(AccessCommand::TimeoutMember {
        workspace,
        person,
        duration,
        reason,
    })
}

/// `access.end_timeout`.
pub(crate) fn end_timeout(workspace: WorkspaceId, person: PersonId) -> Command {
    access(AccessCommand::EndTimeout { workspace, person })
}

/// `access.fetch_bans`: the page `query`.
pub(crate) fn fetch_bans(query: BansQuery) -> Command {
    access(AccessCommand::FetchBans(query))
}

/// `access.fetch_automod_rules`.
pub(crate) fn fetch_automod_rules(workspace: WorkspaceId) -> Command {
    access(AccessCommand::FetchAutomodRules { workspace })
}

/// `access.update_automod` (checked).
pub(crate) fn update_automod(change: AutomodChange) -> Command {
    access(AccessCommand::UpdateAutomod(change))
}

/// `access.fetch_effective_permissions`.
pub(crate) fn fetch_permissions(workspace: WorkspaceId) -> Command {
    access(AccessCommand::FetchEffectivePermissions { workspace })
}

/// `access.fetch_rules_screening`.
pub(crate) fn fetch_rules_screening(workspace: WorkspaceId) -> Command {
    access(AccessCommand::FetchRulesScreening { workspace })
}

/// `access.update_rules_screening`.
pub(crate) fn update_rules_screening(change: ScreeningChange) -> Command {
    access(AccessCommand::UpdateRulesScreening(change))
}

/// `access.agree_to_rules`.
pub(crate) fn agree_to_rules(workspace: WorkspaceId) -> Command {
    access(AccessCommand::AgreeToRules { workspace })
}
