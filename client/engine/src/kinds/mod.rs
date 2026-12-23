//! What kind of command each is, for going again ([`crate::retry::Kind`]):
//! one exhaustive table beside `requests`, so a new command must pick
//! one. With `requests`, the only place naming `Command`'s variants.
//!
//! Keyed are the mutations the gateway runs once per idempotency key
//! (`apps/kizuna/src/gateway/session.rs`, slice 6.3; `join_workspace` in
//! `commands_discover.rs`; `archive_channel` in
//! `commands_channel_settings.rs`).
//!
//! **Set-state** (owner D11, 2026-12-18; F-C21 (a)): the unkeyed
//! mutations that only set a state, which the server, given the same one
//! twice, answers the same and changes nothing more (checked against each
//! handler, 2026-12-21): a reaction on or off, pinned or not, saved, read
//! marks, notifications read by id or channel, the notification
//! preferences, your presence, status, profile and layout, a channel's,
//! a workspace's, a role's and a forum post's settings, joining a channel,
//! hiding one, following a thread, renaming a group DM, Discover's hide,
//! declining an invite, and access's grants, revokes, role order and
//! holders, channel access, unmute, ban and unban, ending a timeout,
//! automod, screening and agreeing to the rules; an edit (the same words
//! make no new revision) and clearing a draft (on the same connection
//! only: [`survives_a_drop`]). They go again while no newer command was
//! asked for the same state ([`target`]).
//!
//! **Not retried** stays every other unkeyed mutation: it may have landed
//! and would do more the second time. Leaving a private channel (the
//! second is refused: you can't see it any more), a draft's update (a
//! second update row), tags with new names (made again under new ids),
//! muting or timing out a member (the end moves later, and it is audited
//! again), reviewing a held message (refused once reviewed), marking every
//! notification read, or a conversation's (a sweep: it would take in ones
//! that came meanwhile),
//! deleting, opening DMs and threads, media's and compliance's (C19–C25,
//! X26: the server keys them first).

mod access;
mod target;

pub(crate) use target::{Target, target};

use kizuna_client_core::backend::{
    AuditCommand, ChannelId, Command, ComplianceCommand, ConversationCommand, DirectoryCommand,
    IdentityCommand, MediaCommand, MessagingCommand, NotificationTarget, ReadStateCommand,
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

/// Whether `command` may go again by itself on a new connection: its kind
/// allows it, and it isn't a draft's. Emptying a draft goes again on the
/// connection it was asked on, but another device may have written while
/// this one was away: the composer asks what is there first (G97).
pub(crate) fn survives_a_drop(command: &Command) -> bool {
    let draft = matches!(
        command,
        Command::Messaging(MessagingCommand::UpdateDraft(_))
    );
    !draft && kind(command) != Kind::NotRetried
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
            | IdentityCommand::SetPresence(_) => Kind::SetState,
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
            | DirectoryCommand::DeclineInvite { .. }
            | DirectoryCommand::SetDiscoverHidden { .. } => Kind::SetState,
            DirectoryCommand::TransferOwnership { .. }
            | DirectoryCommand::LeaveWorkspace { .. }
            | DirectoryCommand::KickMember { .. }
            | DirectoryCommand::InviteMembers { .. } => Kind::NotRetried,
        },
        Command::Conversation(c) => match c {
            ConversationCommand::FetchChannels { .. }
            | ConversationCommand::BrowseChannels { .. }
            | ConversationCommand::FetchChannelDetails { .. }
            | ConversationCommand::FetchCommonChannels { .. }
            | ConversationCommand::SearchChannels { .. }
            | ConversationCommand::FetchDms(_)
            | ConversationCommand::FetchFollowedThreads(_)
            | ConversationCommand::FetchThreads { .. }
            | ConversationCommand::FetchForumPosts(_) => Kind::ReadOnly,
            ConversationCommand::CreateChannel { .. }
            | ConversationCommand::CreateCategory { .. }
            | ConversationCommand::ArchiveChannel { .. } => Kind::Keyed,
            ConversationCommand::UpdateChannel(_)
            | ConversationCommand::JoinChannel { .. }
            | ConversationCommand::HideChannel { .. }
            | ConversationCommand::RenameGroupDm { .. }
            | ConversationCommand::SetThreadFollowing { .. }
            | ConversationCommand::UpdateForumPost(_) => Kind::SetState,
            ConversationCommand::LeaveChannel { .. }
            | ConversationCommand::OpenDm { .. }
            | ConversationCommand::AddToGroupDm { .. }
            | ConversationCommand::LeaveGroupDm { .. }
            | ConversationCommand::CreateThread { .. }
            | ConversationCommand::SetForumTags { .. } => Kind::NotRetried,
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
            MessagingCommand::EditMessage { .. }
            | MessagingCommand::AddReaction { .. }
            | MessagingCommand::RemoveReaction { .. }
            | MessagingCommand::PinMessage { .. }
            | MessagingCommand::UnpinMessage { .. }
            | MessagingCommand::SetSaved(_) => Kind::SetState,
            MessagingCommand::UpdateDraft(change) if change.clear => Kind::SetState,
            // Every other change the gateway doesn't key: never again by
            // themselves.
            MessagingCommand::DeleteMessage { .. }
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
            ReadStateCommand::MarkRead { .. } | ReadStateCommand::SetNotificationPrefs(_) => {
                Kind::SetState
            }
            ReadStateCommand::SetNotificationsRead { target, .. } => match target {
                // A sweep would take in ones that came meanwhile.
                NotificationTarget::All | NotificationTarget::Channel(_) => Kind::NotRetried,
                NotificationTarget::Ids(_) => Kind::SetState,
            },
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
