//! Every command the client sends, built in this one place: the rest of
//! the engine names no `Command` variant, the app hands the engine intents
//! and never a command, and replies are matched by the stores
//! (`kizuna-client-store`), so a change to the command enums touches this
//! file only. Retry, by hand or by the policy ([`crate::retry`]), sends
//! the same command again under its first id: built here too. The one
//! other place naming variants is `kinds.rs`, which only reads them to
//! say how each command may go again.

use kizuna_client_core::backend::{
    CategoryId, ChannelId, ChannelKind, Command, ConversationCommand, DirectoryCommand,
    HistoryAnchor, IdentityCommand, MessagingCommand, PersonId, PreferencesPatch, RevokeTarget,
    WorkspaceId, WorkspaceKind,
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
