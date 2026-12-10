//! The commands tests expect on the wire, spelled out from the contract
//! (not taken from the engine's `requests`, which these check).

use kizuna_client_core::backend::{
    ChannelId, Command, DirectoryCommand, HistoryAnchor, IdentityCommand, MessagingCommand,
    PersonId, PreferencesPatch, RevokeTarget, SendOptions, WorkspaceId,
};

/// `directory.fetch_my_workspaces`.
pub fn my_workspaces() -> Command {
    Command::Directory(DirectoryCommand::FetchMyWorkspaces)
}

/// `directory.fetch_invites`.
pub fn invites(workspace: WorkspaceId) -> Command {
    Command::Directory(DirectoryCommand::FetchInvites { workspace })
}

/// `messaging.subscribe_channels`.
pub fn subscribe(channels: Vec<ChannelId>) -> Command {
    Command::Messaging(MessagingCommand::SubscribeChannels { channels })
}

/// `messaging.fetch_history`: a full page (`limit` 0: the server's).
pub fn history(channel: ChannelId, anchor: HistoryAnchor) -> Command {
    Command::Messaging(MessagingCommand::FetchHistory {
        channel,
        anchor,
        limit: 0,
    })
}

/// `messaging.send_message`.
pub fn send_message(channel: ChannelId, text: &str) -> Command {
    Command::Messaging(MessagingCommand::SendMessage {
        channel,
        text: text.to_owned(),
        options: SendOptions::default(),
    })
}

/// `identity.fetch_profiles`.
pub fn profiles(ids: Vec<PersonId>) -> Command {
    Command::Identity(IdentityCommand::FetchProfiles { ids })
}

/// `identity.fetch_sessions`.
pub fn sessions() -> Command {
    Command::Identity(IdentityCommand::FetchSessions)
}

/// `identity.revoke_session`.
pub fn revoke_sessions(target: RevokeTarget) -> Command {
    Command::Identity(IdentityCommand::RevokeSessions(target))
}

/// `identity.fetch_preferences`.
pub fn preferences() -> Command {
    Command::Identity(IdentityCommand::FetchPreferences)
}

/// `identity.update_preferences`.
pub fn update_preferences(patch: PreferencesPatch) -> Command {
    Command::Identity(IdentityCommand::UpdatePreferences(patch))
}

/// `identity.subscribe_presence`: watch exactly `people`.
pub fn subscribe_presence(people: Vec<PersonId>) -> Command {
    Command::Identity(IdentityCommand::SubscribePresence { people })
}

/// `directory.fetch_my_invites`.
pub fn my_invites() -> Command {
    Command::Directory(DirectoryCommand::FetchMyInvites)
}

/// `directory.reorder_workspaces`: the whole rail.
pub fn reorder_workspaces(order: Vec<WorkspaceId>) -> Command {
    Command::Directory(DirectoryCommand::ReorderWorkspaces { order })
}
