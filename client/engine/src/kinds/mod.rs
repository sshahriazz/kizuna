//! What kind of command each is, for going again ([`crate::retry::Kind`]):
//! one exhaustive table beside `requests`, so a new command must pick
//! one. With `requests`, the only place naming `Command`'s variants.
//!
//! Keyed are the mutations the gateway runs once per idempotency key
//! (`apps/kizuna/src/gateway/session.rs`, slice 6.3; `join_workspace` in
//! `commands_discover.rs`; `archive_channel` in
//! `commands_channel_settings.rs`). A mutation the gateway doesn't key
//! never goes again by itself: it may have landed (C19, C21, C22: of
//! messaging's, only `send_message` is keyed; read state's three, C23,
//! are unkeyed too; so are media's four, C24, access's eighteen, C20:
//! `access`, and compliance's three, C25).

mod access;

use kizuna_client_core::backend::{
    AuditCommand, ChannelId, Command, ComplianceCommand, ConversationCommand, DirectoryCommand,
    IdentityCommand, MediaCommand, MessagingCommand, ReadStateCommand,
};

use crate::retry::Kind;

/// Which latest-wins command it is: what decides whether it is still the
/// latest of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Latest {
    /// `messaging.subscribe_channels`: the whole set; going again, it is
    /// made afresh from the channels wanted now.
    Subscriptions,
    /// `identity.update_preferences`: goes again only while no newer
    /// change was asked.
    Preferences,
    /// `identity.subscribe_presence`: the whole set; going again, it is
    /// made afresh from the people watched now.
    Presence,
    /// `directory.reorder_workspaces`: goes again only while no newer move
    /// was asked.
    WorkspaceOrder,
}

/// `command`'s kind.
pub(crate) fn kind(command: &Command) -> Kind {
    match command {
        Command::Ping => Kind::ReadOnly,
        Command::Identity(c) => match c {
            IdentityCommand::FetchSessions
            | IdentityCommand::FetchProfiles { .. }
            | IdentityCommand::FetchPreferences
            | IdentityCommand::SearchPeople { .. } => Kind::ReadOnly,
            IdentityCommand::RevokeSessions(_) => Kind::Keyed,
            IdentityCommand::UpdatePreferences(_) | IdentityCommand::SubscribePresence { .. } => {
                Kind::LatestWins
            }
            IdentityCommand::UpdateProfile(_)
            | IdentityCommand::SetStatus(_)
            | IdentityCommand::UpdateLayout(_)
            | IdentityCommand::SetPresence(_) => Kind::NotRetried,
        },
        Command::Directory(c) => match c {
            DirectoryCommand::FetchMyWorkspaces
            | DirectoryCommand::FetchInvites { .. }
            | DirectoryCommand::FetchMembers(_)
            | DirectoryCommand::FetchMyInvites
            | DirectoryCommand::DiscoverWorkspaces(_)
            | DirectoryCommand::PreviewWorkspace { .. }
            | DirectoryCommand::FetchDiscoverHidden { .. } => Kind::ReadOnly,
            DirectoryCommand::CreateWorkspace { .. }
            | DirectoryCommand::CreateInvite { .. }
            | DirectoryCommand::RevokeInvite { .. }
            | DirectoryCommand::AcceptInvite { .. }
            | DirectoryCommand::JoinWorkspace { .. } => Kind::Keyed,
            DirectoryCommand::ReorderWorkspaces { .. } => Kind::LatestWins,
            DirectoryCommand::UpdateWorkspace(_)
            | DirectoryCommand::TransferOwnership { .. }
            | DirectoryCommand::LeaveWorkspace { .. }
            | DirectoryCommand::KickMember { .. }
            | DirectoryCommand::InviteMembers { .. }
            | DirectoryCommand::DeclineInvite { .. }
            | DirectoryCommand::SetDiscoverHidden { .. } => Kind::NotRetried,
        },
        Command::Conversation(c) => match c {
            ConversationCommand::FetchChannels { .. }
            | ConversationCommand::BrowseChannels { .. }
            | ConversationCommand::FetchChannelDetails { .. }
            | ConversationCommand::FetchCommonChannels { .. }
            | ConversationCommand::SearchChannels { .. }
            | ConversationCommand::FetchDms(_)
            | ConversationCommand::FetchFollowedThreads(_)
            | ConversationCommand::FetchForumPosts(_) => Kind::ReadOnly,
            ConversationCommand::CreateChannel { .. }
            | ConversationCommand::CreateCategory { .. }
            | ConversationCommand::ArchiveChannel { .. } => Kind::Keyed,
            ConversationCommand::UpdateChannel(_)
            | ConversationCommand::JoinChannel { .. }
            | ConversationCommand::LeaveChannel { .. }
            | ConversationCommand::HideChannel { .. }
            | ConversationCommand::OpenDm { .. }
            | ConversationCommand::AddToGroupDm { .. }
            | ConversationCommand::RenameGroupDm { .. }
            | ConversationCommand::LeaveGroupDm { .. }
            | ConversationCommand::CreateThread { .. }
            | ConversationCommand::SetThreadFollowing { .. }
            | ConversationCommand::SetForumTags { .. }
            | ConversationCommand::UpdateForumPost(_) => Kind::NotRetried,
        },
        Command::Messaging(c) => match c {
            MessagingCommand::FetchHistory { .. }
            | MessagingCommand::FetchChannelDeltas { .. }
            | MessagingCommand::FetchRevisions(_)
            | MessagingCommand::FetchReactions(_)
            | MessagingCommand::FetchPins { .. }
            | MessagingCommand::FetchSaved(_)
            | MessagingCommand::FetchScheduled
            | MessagingCommand::FetchHeldMessages(_)
            | MessagingCommand::FetchDrafts
            | MessagingCommand::FetchDraft { .. }
            | MessagingCommand::FetchWorkspaceStats { .. }
            | MessagingCommand::SearchMessages(_) => Kind::ReadOnly,
            MessagingCommand::SendMessage { .. } => Kind::Keyed,
            MessagingCommand::SubscribeChannels { .. } => Kind::LatestWins,
            // Every change the gateway doesn't key: never again by
            // themselves.
            MessagingCommand::EditMessage { .. }
            | MessagingCommand::DeleteMessage { .. }
            | MessagingCommand::AddReaction { .. }
            | MessagingCommand::RemoveReaction { .. }
            | MessagingCommand::PinMessage { .. }
            | MessagingCommand::UnpinMessage { .. }
            | MessagingCommand::SetSaved(_)
            | MessagingCommand::ScheduleMessage { .. }
            | MessagingCommand::RescheduleMessage { .. }
            | MessagingCommand::CancelScheduledMessage { .. }
            | MessagingCommand::ReviewHeldMessage { .. }
            | MessagingCommand::StartTyping { .. }
            | MessagingCommand::UpdateDraft(_) => Kind::NotRetried,
        },
        Command::ReadState(c) => match c {
            ReadStateCommand::FetchReadStates { .. }
            | ReadStateCommand::FetchNotifications(_)
            | ReadStateCommand::FetchNotificationPrefs => Kind::ReadOnly,
            ReadStateCommand::MarkRead { .. }
            | ReadStateCommand::SetNotificationsRead { .. }
            | ReadStateCommand::SetNotificationPrefs(_) => Kind::NotRetried,
        },
        Command::Media(c) => match c {
            MediaCommand::AuthorizeDownloads { .. } | MediaCommand::FetchChannelFiles(_) => {
                Kind::ReadOnly
            }
            MediaCommand::BeginUpload { .. }
            | MediaCommand::BeginPreview(_)
            | MediaCommand::BeginPicture(_)
            | MediaCommand::CancelUpload { .. } => Kind::NotRetried,
        },
        Command::Access(c) => access::kind(c),
        Command::Audit(c) => match c {
            AuditCommand::FetchAuditEvents(_) => Kind::ReadOnly,
        },
        Command::Compliance(c) => match c {
            ComplianceCommand::FetchDataRequests => Kind::ReadOnly,
            ComplianceCommand::RequestDataExport
            | ComplianceCommand::RequestAccountErasure { .. }
            | ComplianceCommand::CancelAccountErasure => Kind::NotRetried,
        },
    }
}

/// Which latest-wins command `command` is (`None`: not one).
pub(crate) fn latest(command: &Command) -> Option<Latest> {
    match command {
        Command::Messaging(MessagingCommand::SubscribeChannels { .. }) => {
            Some(Latest::Subscriptions)
        }
        Command::Identity(IdentityCommand::UpdatePreferences(_)) => Some(Latest::Preferences),
        Command::Identity(IdentityCommand::SubscribePresence { .. }) => Some(Latest::Presence),
        Command::Directory(DirectoryCommand::ReorderWorkspaces { .. }) => {
            Some(Latest::WorkspaceOrder)
        }
        _ => None,
    }
}

/// The channel `command` sends your message to, if it is a send (your
/// sends to one channel go in the order written).
pub(crate) fn sends_to(command: &Command) -> Option<ChannelId> {
    match command {
        Command::Messaging(MessagingCommand::SendMessage { channel, .. }) => Some(*channel),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
