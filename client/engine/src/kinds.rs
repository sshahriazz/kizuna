//! What kind of command each is, for going again ([`crate::retry::Kind`]):
//! one exhaustive table beside `requests.rs`, so a new command must pick
//! one. With `requests.rs`, the only place naming `Command`'s variants.
//!
//! Keyed are the mutations the gateway runs once per idempotency key
//! (`apps/kizuna/src/gateway/session.rs`, slice 6.3; `join_workspace` in
//! `commands_discover.rs`; `archive_channel` in
//! `commands_channel_settings.rs`). A mutation the gateway doesn't key
//! never goes again by itself: it may have landed (C19, C21).

use kizuna_client_core::backend::{
    ChannelId, Command, ConversationCommand, DirectoryCommand, IdentityCommand, MessagingCommand,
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
            MessagingCommand::FetchHistory { .. } => Kind::ReadOnly,
            MessagingCommand::SendMessage { .. } => Kind::Keyed,
            MessagingCommand::SubscribeChannels { .. } => Kind::LatestWins,
            // The old unkeyed post (slice 2.x): never again by itself.
            MessagingCommand::Post { .. } => Kind::NotRetried,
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
mod tests {
    use kizuna_client_core::backend::{PreferencesPatch, RevokeTarget};

    use super::*;
    use crate::requests;

    #[test]
    fn each_command_has_its_kind() {
        let team = kizuna_client_core::backend::Id::from_u128(1);
        let general = kizuna_client_core::backend::Id::from_u128(2);
        let rows: Vec<(Command, Kind)> = vec![
            (Command::Ping, Kind::ReadOnly),
            (requests::my_workspaces(), Kind::ReadOnly),
            (requests::channels(team), Kind::ReadOnly),
            (requests::invites(team), Kind::ReadOnly),
            (requests::sessions(), Kind::ReadOnly),
            (requests::preferences(), Kind::ReadOnly),
            (requests::profiles(Vec::new()), Kind::ReadOnly),
            (
                requests::history(general, kizuna_client_core::backend::HistoryAnchor::Latest),
                Kind::ReadOnly,
            ),
            (requests::send_message(general, "hi".into()), Kind::Keyed),
            (
                requests::revoke_sessions(RevokeTarget::AllOthers),
                Kind::Keyed,
            ),
            (
                requests::create_workspace(
                    "Acme".into(),
                    kizuna_client_core::backend::WorkspaceKind::Team,
                ),
                Kind::Keyed,
            ),
            (requests::create_invite(team, 0, 0), Kind::Keyed),
            (requests::revoke_invite(team, "c".into()), Kind::Keyed),
            (requests::accept_invite("c".into()), Kind::Keyed),
            (
                requests::create_channel(team, "x".into(), None, String::new()),
                Kind::Keyed,
            ),
            (requests::create_category(team, "x".into()), Kind::Keyed),
            (requests::subscribe(vec![general]), Kind::LatestWins),
            (
                requests::update_preferences(PreferencesPatch::default()),
                Kind::LatestWins,
            ),
            (
                Command::Messaging(MessagingCommand::Post {
                    conversation: "c".into(),
                    text: "hi".into(),
                }),
                Kind::NotRetried,
            ),
        ];
        let rows = rows
            .into_iter()
            .chain(c19_rows(team))
            .chain(c21_rows(team, general));
        for (command, want) in rows {
            assert_eq!(kind(&command), want, "{command:?}");
            assert_eq!(
                latest(&command).is_some(),
                want == Kind::LatestWins,
                "{command:?}"
            );
        }
        assert_eq!(
            sends_to(&requests::send_message(general, "hi".into())),
            Some(general)
        );
        assert_eq!(sends_to(&requests::subscribe(vec![general])), None);
    }

    /// Identity's and the directory's (C19): queries read only; joining
    /// keyed (the gateway keys it); the whole presence set and the rail's
    /// order latest-wins; the rest not again by themselves.
    fn c19_rows(team: kizuna_client_core::backend::WorkspaceId) -> Vec<(Command, Kind)> {
        use kizuna_client_core::backend::{
            CustomStatus, DiscoverQuery, LayoutPatch, MemberQuery, PresenceChange, ProfilePatch,
            WorkspaceChange,
        };
        let ada = kizuna_client_core::backend::Id::from_u128(3);
        vec![
            (
                requests::search_people("ad".into(), None, 0),
                Kind::ReadOnly,
            ),
            (
                requests::fetch_members(MemberQuery::everyone(team)),
                Kind::ReadOnly,
            ),
            (requests::my_invites(), Kind::ReadOnly),
            (requests::discover(DiscoverQuery::default()), Kind::ReadOnly),
            (requests::preview_workspace(team), Kind::ReadOnly),
            (requests::discover_hidden(None, 0), Kind::ReadOnly),
            (requests::join_workspace(team), Kind::Keyed),
            (requests::subscribe_presence(vec![ada]), Kind::LatestWins),
            (requests::reorder_workspaces(vec![team]), Kind::LatestWins),
            (
                requests::update_profile(ProfilePatch::default()),
                Kind::NotRetried,
            ),
            (
                requests::set_status(CustomStatus::default()),
                Kind::NotRetried,
            ),
            (
                requests::update_layout(LayoutPatch::default()),
                Kind::NotRetried,
            ),
            (
                requests::set_presence(PresenceChange::default()),
                Kind::NotRetried,
            ),
            (
                requests::update_workspace(WorkspaceChange::of(team)),
                Kind::NotRetried,
            ),
            (requests::transfer_ownership(team, ada), Kind::NotRetried),
            (requests::leave_workspace(team), Kind::NotRetried),
            (
                requests::kick_member(team, ada, String::new()),
                Kind::NotRetried,
            ),
            (requests::invite_members(team, vec![ada]), Kind::NotRetried),
            (requests::decline_invite("c".into()), Kind::NotRetried),
            (requests::set_discover_hidden(team, true), Kind::NotRetried),
        ]
    }

    /// Conversation's (C21): queries read only; archiving keyed (the
    /// gateway keys it); the rest not again by themselves (the gateway
    /// doesn't key them).
    fn c21_rows(
        team: kizuna_client_core::backend::WorkspaceId,
        general: ChannelId,
    ) -> Vec<(Command, Kind)> {
        use kizuna_client_core::backend::{
            ChannelChange, DmQuery, ForumPostChange, ForumQuery, ThreadsQuery,
        };
        let ada = kizuna_client_core::backend::Id::from_u128(3);
        let root = kizuna_client_core::backend::Id::from_u128(4);
        vec![
            (
                requests::browse_channels(team, String::new()),
                Kind::ReadOnly,
            ),
            (requests::channel_details(general), Kind::ReadOnly),
            (requests::common_channels(team, ada), Kind::ReadOnly),
            (
                requests::search_channels("gen".into(), None, 0),
                Kind::ReadOnly,
            ),
            (requests::fetch_dms(DmQuery::default()), Kind::ReadOnly),
            (
                requests::followed_threads(ThreadsQuery::default()),
                Kind::ReadOnly,
            ),
            (
                requests::forum_posts(ForumQuery::first(general)),
                Kind::ReadOnly,
            ),
            (requests::archive_channel(general), Kind::Keyed),
            (
                requests::update_channel(ChannelChange::of(general)),
                Kind::NotRetried,
            ),
            (requests::join_channel(general), Kind::NotRetried),
            (requests::leave_channel(general), Kind::NotRetried),
            (requests::hide_channel(general, true), Kind::NotRetried),
            (requests::open_dm(vec![ada]), Kind::NotRetried),
            (
                requests::add_to_group_dm(general, vec![ada]),
                Kind::NotRetried,
            ),
            (
                requests::rename_group_dm(general, String::new()),
                Kind::NotRetried,
            ),
            (requests::leave_group_dm(general), Kind::NotRetried),
            (requests::create_thread(general, root), Kind::NotRetried),
            (
                requests::set_thread_following(general, false),
                Kind::NotRetried,
            ),
            (
                requests::set_forum_tags(general, Vec::new()),
                Kind::NotRetried,
            ),
            (
                requests::update_forum_post(ForumPostChange::of(general)),
                Kind::NotRetried,
            ),
        ]
    }
}
