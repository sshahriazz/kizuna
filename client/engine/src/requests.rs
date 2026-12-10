//! Every command the client sends, built in this one place: the rest of
//! the engine names no `Command` variant, the app hands the engine intents
//! and never a command, and replies are matched by the stores
//! (`kizuna-client-store`), so a change to the command enums touches this
//! file only. Retry, by hand or by the policy ([`crate::retry`]), sends
//! the same command again under its first id: built here too. The one
//! other place naming variants is `kinds.rs`, which only reads them to
//! say how each command may go again.

use kizuna_client_core::backend::{
    CategoryId, ChannelId, ChannelKind, Command, ConversationCommand, CustomStatus,
    DirectoryCommand, DiscoverQuery, HistoryAnchor, IdentityCommand, LayoutPatch, MemberQuery,
    MessagingCommand, PersonId, PreferencesPatch, PresenceChange, ProfilePatch, RevokeTarget,
    WorkspaceChange, WorkspaceId, WorkspaceKind,
};

/// `directory.fetch_my_workspaces`.
pub(crate) fn my_workspaces() -> Command {
    Command::Directory(DirectoryCommand::FetchMyWorkspaces)
}

/// `conversation.fetch_channels` for `workspace`.
pub(crate) fn channels(workspace: WorkspaceId) -> Command {
    Command::Conversation(ConversationCommand::FetchChannels { workspace })
}

/// `messaging.subscribe_channels`: receive these channels live.
pub(crate) fn subscribe(channels: Vec<ChannelId>) -> Command {
    Command::Messaging(MessagingCommand::SubscribeChannels { channels })
}

/// `messaging.fetch_history`: a full page of `channel` from `anchor`.
pub(crate) fn history(channel: ChannelId, anchor: HistoryAnchor) -> Command {
    Command::Messaging(MessagingCommand::FetchHistory {
        channel,
        anchor,
        limit: 0,
    })
}

/// `identity.fetch_profiles` for `ids`.
pub(crate) fn profiles(ids: Vec<PersonId>) -> Command {
    Command::Identity(IdentityCommand::FetchProfiles { ids })
}

/// `messaging.send_message`: `text` (checked) to `channel`; Retry builds
/// it again from what the store kept, and sends it under its first id.
pub(crate) fn send_message(channel: ChannelId, text: String) -> Command {
    Command::Messaging(MessagingCommand::SendMessage { channel, text })
}

/// `identity.fetch_sessions`.
pub(crate) fn sessions() -> Command {
    Command::Identity(IdentityCommand::FetchSessions)
}

/// `identity.revoke_session` for `target`.
pub(crate) fn revoke_sessions(target: RevokeTarget) -> Command {
    Command::Identity(IdentityCommand::RevokeSessions(target))
}

/// `identity.fetch_preferences`.
pub(crate) fn preferences() -> Command {
    Command::Identity(IdentityCommand::FetchPreferences)
}

/// `identity.update_preferences` with `patch`.
pub(crate) fn update_preferences(patch: PreferencesPatch) -> Command {
    Command::Identity(IdentityCommand::UpdatePreferences(patch))
}

/// `conversation.create_channel`: a public text channel.
pub(crate) fn create_channel(
    workspace: WorkspaceId,
    name: String,
    category: Option<CategoryId>,
    topic: String,
) -> Command {
    Command::Conversation(ConversationCommand::CreateChannel {
        workspace,
        name,
        kind: ChannelKind::Text,
        category,
        private: false,
        topic,
    })
}

/// `conversation.create_category`.
pub(crate) fn create_category(workspace: WorkspaceId, name: String) -> Command {
    Command::Conversation(ConversationCommand::CreateCategory { workspace, name })
}

/// `directory.create_workspace`.
pub(crate) fn create_workspace(name: String, kind: WorkspaceKind) -> Command {
    Command::Directory(DirectoryCommand::CreateWorkspace { name, kind })
}

/// `directory.create_invite`.
pub(crate) fn create_invite(workspace: WorkspaceId, expires_in_s: u32, max_uses: u32) -> Command {
    Command::Directory(DirectoryCommand::CreateInvite {
        workspace,
        expires_in_s,
        max_uses,
    })
}

/// `directory.fetch_invites`.
pub(crate) fn invites(workspace: WorkspaceId) -> Command {
    Command::Directory(DirectoryCommand::FetchInvites { workspace })
}

/// `directory.revoke_invite`.
pub(crate) fn revoke_invite(workspace: WorkspaceId, code: String) -> Command {
    Command::Directory(DirectoryCommand::RevokeInvite { workspace, code })
}

/// `directory.accept_invite`.
pub(crate) fn accept_invite(code: String) -> Command {
    Command::Directory(DirectoryCommand::AcceptInvite { code })
}

// ── Identity (C19) ──────────────────────────────────────────────────────

/// `identity.update_profile` with `patch`.
pub(crate) fn update_profile(patch: ProfilePatch) -> Command {
    Command::Identity(IdentityCommand::UpdateProfile(patch))
}

/// `identity.set_status` (nothing in it clears it).
pub(crate) fn set_status(status: CustomStatus) -> Command {
    Command::Identity(IdentityCommand::SetStatus(status))
}

/// `identity.update_layout` with `patch`.
pub(crate) fn update_layout(patch: LayoutPatch) -> Command {
    Command::Identity(IdentityCommand::UpdateLayout(patch))
}

/// `identity.set_presence`.
pub(crate) fn set_presence(change: PresenceChange) -> Command {
    Command::Identity(IdentityCommand::SetPresence(change))
}

/// `identity.subscribe_presence`: watch exactly `people`.
pub(crate) fn subscribe_presence(people: Vec<PersonId>) -> Command {
    Command::Identity(IdentityCommand::SubscribePresence { people })
}

/// `identity.search_people`.
pub(crate) fn search_people(query: String, workspace: Option<WorkspaceId>, limit: u32) -> Command {
    Command::Identity(IdentityCommand::SearchPeople {
        query,
        workspace,
        limit,
    })
}

// ── The directory (C19) ─────────────────────────────────────────────────

/// `directory.update_workspace`.
pub(crate) fn update_workspace(change: WorkspaceChange) -> Command {
    Command::Directory(DirectoryCommand::UpdateWorkspace(change))
}

/// `directory.transfer_ownership`.
pub(crate) fn transfer_ownership(workspace: WorkspaceId, to: PersonId) -> Command {
    Command::Directory(DirectoryCommand::TransferOwnership { workspace, to })
}

/// `directory.reorder_workspaces`: the rail's order.
pub(crate) fn reorder_workspaces(order: Vec<WorkspaceId>) -> Command {
    Command::Directory(DirectoryCommand::ReorderWorkspaces { order })
}

/// `directory.leave_workspace`.
pub(crate) fn leave_workspace(workspace: WorkspaceId) -> Command {
    Command::Directory(DirectoryCommand::LeaveWorkspace { workspace })
}

/// `directory.kick_member`.
pub(crate) fn kick_member(workspace: WorkspaceId, person: PersonId, reason: String) -> Command {
    Command::Directory(DirectoryCommand::KickMember {
        workspace,
        person,
        reason,
    })
}

/// `directory.fetch_members`.
pub(crate) fn fetch_members(query: MemberQuery) -> Command {
    Command::Directory(DirectoryCommand::FetchMembers(query))
}

/// `directory.invite_members`.
pub(crate) fn invite_members(workspace: WorkspaceId, people: Vec<PersonId>) -> Command {
    Command::Directory(DirectoryCommand::InviteMembers { workspace, people })
}

/// `directory.fetch_my_invites`.
pub(crate) fn my_invites() -> Command {
    Command::Directory(DirectoryCommand::FetchMyInvites)
}

/// `directory.decline_invite`.
pub(crate) fn decline_invite(code: String) -> Command {
    Command::Directory(DirectoryCommand::DeclineInvite { code })
}

/// `directory.discover_workspaces`.
pub(crate) fn discover(query: DiscoverQuery) -> Command {
    Command::Directory(DirectoryCommand::DiscoverWorkspaces(query))
}

/// `directory.preview_workspace`.
pub(crate) fn preview_workspace(workspace: WorkspaceId) -> Command {
    Command::Directory(DirectoryCommand::PreviewWorkspace { workspace })
}

/// `directory.join_workspace`.
pub(crate) fn join_workspace(workspace: WorkspaceId) -> Command {
    Command::Directory(DirectoryCommand::JoinWorkspace { workspace })
}

/// `directory.set_discover_hidden`.
pub(crate) fn set_discover_hidden(workspace: WorkspaceId, hidden: bool) -> Command {
    Command::Directory(DirectoryCommand::SetDiscoverHidden { workspace, hidden })
}

/// `directory.fetch_discover_hidden`.
pub(crate) fn discover_hidden(before: Option<(i64, WorkspaceId)>, limit: u32) -> Command {
    Command::Directory(DirectoryCommand::FetchDiscoverHidden { before, limit })
}
