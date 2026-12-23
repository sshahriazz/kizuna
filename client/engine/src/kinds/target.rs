//! Which state a command sets ([`target`]), so a set-state command held to
//! go again (`retry::Kind::SetState`) never undoes a newer one: once
//! another command for the same state is asked (the reaction taken off
//! again, the message unpinned, the role changed again), the older one is
//! answered with its failure instead of going again (`retrying`).
//!
//! Every command that changes such a state names it, set-state or not
//! (leaving a channel supersedes a held join of it). A state no newer
//! command can undo has none: read marks only move forward.

use kizuna_client_core::backend::{
    AccessCommand, ChannelId, Command, ConversationCommand, DirectoryCommand, IdentityCommand,
    MessageId, MessagingCommand, NotificationId, NotificationTarget, PersonId, ReadStateCommand,
    RoleId, Subject, WorkspaceId,
};

/// A state commands set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// Your profile, status, layout or presence.
    Profile,
    Status,
    Layout,
    Presence,
    /// A workspace's settings; whether Discover hides it.
    Workspace(WorkspaceId),
    DiscoverHidden(WorkspaceId),
    /// An invite you were sent, by its code.
    Invite(String),
    /// A channel's (or group DM's) settings; your membership of it; whether
    /// it is hidden; whether you follow it (a thread); a forum post's
    /// settings.
    Channel(ChannelId),
    Membership(ChannelId),
    Hidden(ChannelId),
    Following(ChannelId),
    ForumPost(ChannelId),
    /// A message's words; one reaction of yours on it; whether it is
    /// pinned; whether you saved it.
    Message(MessageId),
    Reaction(MessageId, String),
    Pin(MessageId),
    Saved(MessageId),
    /// Your draft in a channel.
    Draft(ChannelId),
    /// What the search overlay shows: a search sets nothing on the server,
    /// but an older one's answer is no use once a newer was asked.
    MessageSearch,
    /// These notifications of yours read or not (sorted); all of them, or a
    /// conversation's (a sweep, superseding any held for some); your
    /// notification preferences.
    Notifications(Vec<NotificationId>),
    AllNotifications,
    NotificationsIn(ChannelId),
    NotificationPrefs,
    /// A role's settings; the roles' order; who holds which.
    Role(RoleId),
    RoleOrder(WorkspaceId),
    MemberRoles(WorkspaceId, PersonId),
    /// A capability granted (or not) to someone.
    Grant(WorkspaceId, String, Subject),
    /// Someone's access to a channel; their mute there.
    ChannelAccess(ChannelId, Subject),
    Mute(ChannelId, PersonId),
    /// A member banned or not; timed out or not.
    Ban(WorkspaceId, PersonId),
    Timeout(WorkspaceId, PersonId),
    /// A workspace's automod rules; its rules screening; your agreeing to
    /// its rules.
    Automod(WorkspaceId),
    Screening(WorkspaceId),
    Rules(WorkspaceId),
}

impl Target {
    /// Whether a command for this state, asked after one for `older`,
    /// makes the older one stale: the same state, or a sweep of the
    /// notifications over some of them (one in another conversation is
    /// answered with its failure too: the safe side).
    pub(crate) fn supersedes(&self, older: &Self) -> bool {
        match (self, older) {
            (
                Self::AllNotifications | Self::NotificationsIn(_),
                Self::Notifications(_) | Self::AllNotifications | Self::NotificationsIn(_),
            ) => true,
            (Self::Notifications(new), Self::Notifications(old)) => {
                new.iter().any(|id| old.binary_search(id).is_ok())
            }
            _ => self == older,
        }
    }
}

/// The state `command` sets, if it sets one a newer command could undo (or
/// what it shows, if a newer one replaces it: a message search).
pub(crate) fn target(command: &Command) -> Option<Target> {
    match command {
        Command::Identity(c) => identity(c),
        Command::Directory(c) => directory(c),
        Command::Conversation(c) => conversation(c),
        Command::Messaging(c) => messaging(c),
        Command::ReadState(c) => match c {
            ReadStateCommand::SetNotificationsRead { target, .. } => Some(match target {
                NotificationTarget::Ids(ids) => {
                    let mut ids = ids.clone();
                    ids.sort_unstable();
                    ids.dedup();
                    Target::Notifications(ids)
                }
                NotificationTarget::All => Target::AllNotifications,
                NotificationTarget::Channel(channel) => Target::NotificationsIn(*channel),
            }),
            ReadStateCommand::SetNotificationPrefs(_) => Some(Target::NotificationPrefs),
            // Forward only: an older mark never undoes a newer one.
            ReadStateCommand::MarkRead { .. }
            | ReadStateCommand::FetchReadStates { .. }
            | ReadStateCommand::FetchNotifications(_)
            | ReadStateCommand::FetchNotificationPrefs => None,
        },
        Command::Access(c) => access(c),
        Command::Ping | Command::Media(_) | Command::Audit(_) | Command::Compliance(_) => None,
    }
}

fn identity(c: &IdentityCommand) -> Option<Target> {
    match c {
        IdentityCommand::UpdateProfile(_) => Some(Target::Profile),
        IdentityCommand::SetStatus(_) => Some(Target::Status),
        IdentityCommand::UpdateLayout(_) => Some(Target::Layout),
        IdentityCommand::SetPresence(_) => Some(Target::Presence),
        _ => None,
    }
}

fn directory(c: &DirectoryCommand) -> Option<Target> {
    match c {
        DirectoryCommand::UpdateWorkspace(change) => Some(Target::Workspace(change.workspace)),
        DirectoryCommand::SetDiscoverHidden { workspace, .. } => {
            Some(Target::DiscoverHidden(*workspace))
        }
        DirectoryCommand::DeclineInvite { code } | DirectoryCommand::AcceptInvite { code } => {
            Some(Target::Invite(code.clone()))
        }
        _ => None,
    }
}

fn conversation(c: &ConversationCommand) -> Option<Target> {
    match c {
        ConversationCommand::UpdateChannel(change) => Some(Target::Channel(change.channel)),
        ConversationCommand::RenameGroupDm { channel, .. } => Some(Target::Channel(*channel)),
        ConversationCommand::JoinChannel { channel }
        | ConversationCommand::LeaveChannel { channel }
        | ConversationCommand::LeaveGroupDm { channel } => Some(Target::Membership(*channel)),
        ConversationCommand::HideChannel { channel, .. } => Some(Target::Hidden(*channel)),
        ConversationCommand::SetThreadFollowing { thread, .. } => Some(Target::Following(*thread)),
        ConversationCommand::UpdateForumPost(change) => Some(Target::ForumPost(change.post)),
        _ => None,
    }
}

fn messaging(c: &MessagingCommand) -> Option<Target> {
    match c {
        MessagingCommand::EditMessage { message, .. }
        | MessagingCommand::DeleteMessage { message, .. } => Some(Target::Message(*message)),
        MessagingCommand::AddReaction { message, emoji, .. }
        | MessagingCommand::RemoveReaction { message, emoji, .. } => {
            Some(Target::Reaction(*message, emoji.clone()))
        }
        MessagingCommand::PinMessage { message, .. }
        | MessagingCommand::UnpinMessage { message, .. } => Some(Target::Pin(*message)),
        MessagingCommand::SetSaved(change) => Some(Target::Saved(change.message)),
        MessagingCommand::UpdateDraft(change) => Some(Target::Draft(change.channel)),
        MessagingCommand::SearchMessages(_) => Some(Target::MessageSearch),
        _ => None,
    }
}

fn access(c: &AccessCommand) -> Option<Target> {
    match c {
        AccessCommand::UpdateRole(change) => Some(Target::Role(change.role)),
        AccessCommand::DeleteRole { role } => Some(Target::Role(*role)),
        AccessCommand::ReorderRoles { workspace, .. } => Some(Target::RoleOrder(*workspace)),
        AccessCommand::SetMemberRoles {
            workspace, person, ..
        } => Some(Target::MemberRoles(*workspace, *person)),
        AccessCommand::Grant(grant) => Some(Target::Grant(
            grant.workspace,
            grant.capability.clone(),
            grant.to,
        )),
        AccessCommand::Revoke {
            workspace,
            capability,
            from,
        } => Some(Target::Grant(*workspace, capability.clone(), *from)),
        AccessCommand::SetChannelAccess { channel, to, .. } => {
            Some(Target::ChannelAccess(*channel, *to))
        }
        AccessCommand::AddToChannel {
            channel, person, ..
        } => Some(Target::ChannelAccess(*channel, Subject::Person(*person))),
        AccessCommand::RemoveChannelAccess { channel, from } => {
            Some(Target::ChannelAccess(*channel, *from))
        }
        AccessCommand::MuteMember {
            channel, person, ..
        }
        | AccessCommand::UnmuteMember { channel, person } => Some(Target::Mute(*channel, *person)),
        AccessCommand::BanMember {
            workspace, person, ..
        }
        | AccessCommand::UnbanMember { workspace, person } => {
            Some(Target::Ban(*workspace, *person))
        }
        AccessCommand::TimeoutMember {
            workspace, person, ..
        }
        | AccessCommand::EndTimeout { workspace, person } => {
            Some(Target::Timeout(*workspace, *person))
        }
        AccessCommand::UpdateAutomod(change) => Some(Target::Automod(change.workspace)),
        AccessCommand::UpdateRulesScreening(change) => Some(Target::Screening(change.workspace)),
        AccessCommand::AgreeToRules { workspace } => Some(Target::Rules(*workspace)),
        _ => None,
    }
}
