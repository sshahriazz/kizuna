//! The commands the engine sends of its own accord, built in this one
//! place: the rest of the engine names no `Command` variant, and replies
//! are matched by the stores (`kizuna-client-store`), so a change to the
//! command enums (C12 splits them by context) touches this file only.

use kizuna_client_core::backend::{
    ChannelId, Command, ConversationCommand, DirectoryCommand, HistoryAnchor, IdentityCommand,
    MessagingCommand, PersonId, PreferencesPatch, RevokeTarget, WorkspaceId,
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

/// `messaging.send_message`: `text` (checked) to `channel`. A retried
/// send is the store's to rebuild (`Messages::retry`), under its first id.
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
