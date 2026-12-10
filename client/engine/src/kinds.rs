//! What kind of command each is, for going again ([`crate::retry::Kind`]):
//! one exhaustive table beside `requests.rs`, so a new command must pick
//! one. With `requests.rs`, the only place naming `Command`'s variants.
//!
//! Keyed are the mutations the gateway runs once per idempotency key
//! (`apps/kizuna/src/gateway/session.rs`, slice 6.3).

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
}

/// `command`'s kind.
pub(crate) fn kind(command: &Command) -> Kind {
    match command {
        Command::Ping => Kind::ReadOnly,
        Command::Identity(c) => match c {
            IdentityCommand::FetchSessions
            | IdentityCommand::FetchProfiles { .. }
            | IdentityCommand::FetchPreferences => Kind::ReadOnly,
            IdentityCommand::RevokeSessions(_) => Kind::Keyed,
            IdentityCommand::UpdatePreferences(_) => Kind::LatestWins,
        },
        Command::Directory(c) => match c {
            DirectoryCommand::FetchMyWorkspaces | DirectoryCommand::FetchInvites { .. } => {
                Kind::ReadOnly
            }
            DirectoryCommand::CreateWorkspace { .. }
            | DirectoryCommand::CreateInvite { .. }
            | DirectoryCommand::RevokeInvite { .. }
            | DirectoryCommand::AcceptInvite { .. } => Kind::Keyed,
        },
        Command::Conversation(c) => match c {
            ConversationCommand::FetchChannels { .. } => Kind::ReadOnly,
            ConversationCommand::CreateChannel { .. }
            | ConversationCommand::CreateCategory { .. } => Kind::Keyed,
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
}
