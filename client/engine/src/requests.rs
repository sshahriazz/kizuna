//! The commands the engine sends of its own accord, built in this one
//! place: the rest of the engine names no `Command` variant, and replies
//! are matched by the stores (`kizuna-client-store`), so a change to the
//! command enums (C12 splits them by context) touches this file only.

use kizuna_client_core::backend::{
    ChannelId, Command, ConversationCommand, DirectoryCommand, HistoryAnchor, IdentityCommand,
    MessagingCommand, PersonId, WorkspaceId,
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
