//! The conformance harness (C32; docs/01-SOFTWARE-DESIGN.md §6.1,
//! "Keeping the mock honest"): one set of scenarios, each a command the
//! client speaks, run through the [`Backend`] trait against two backends:
//!
//! - **the mock** ([`MockBackend`], this crate's `tests/mock.rs`), on a
//!   simulated clock: every run, everywhere;
//! - **a real server** (the server's own integration tests,
//!   `apps/kizuna/src/gateway/tests/socket/conformance.rs`): a node on a
//!   spare port with a fresh Postgres database, a real SpiceDB and the fake
//!   identity provider, talked to by the desktop's own live connection
//!   (`LiveBackend`), as the server's socket tests run it, in CI too. It
//!   skips without `KIZUNA_TEST_DATABASE_URL` and fails instead when
//!   `KIZUNA_REQUIRE_CONFORMANCE` is set.
//!
//! Where the two disagree the server is the spec: the mock is fixed (its
//! fixes are listed in the commit that brought this harness). A
//! disagreement that can't be fixed yet is a [`Gap`]: the scenario says
//! what each side answers, so closing the gap fails it until the gap goes.
//!
//! **Scenarios** ([`scenarios`]) each open a fresh [`World`]: a person
//! signed in on one connection ([`World::me`]), a server admin, with no
//! workspaces, and the means to stand in for other people (someone else's
//! workspace, someone joining, an invite to them). Each asserts the reply
//! and what is pushed after it ([`Conn::expect_push`],
//! [`Conn::expect_quiet`]). [`run_all`] runs them all and records which
//! commands were sent; [`Report::assert_passed`] fails on any failure and
//! on any command in [`COMMANDS`] no scenario sent.
//!
//! **Run:** `just conformance` (both backends; the server's side needs
//! Postgres and the `spicedb` binary, as `just test` does).

mod check;
mod compliance_names;
mod conn;
mod mock_world;
mod scenarios;
mod world;

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

pub use check::{Failure, is_refusal};
pub use conn::{Answer, Clock, Conn, QUIET, WAIT};
pub use kizuna_client_core::backend::{Backend, MockBackend};
pub use mock_world::MockWorld;
pub use world::{Gap, Invited, Listed, Person, Theirs, World};

use kizuna_client_core::backend::{
    AccessCommand, Command, ConversationCommand, DirectoryCommand, IdentityCommand, MediaCommand,
    MessagingCommand, ReadStateCommand,
};
use kizuna_contract_access::{
    self as access, channel_access, moderation, permissions, roles, screening,
};
use kizuna_contract_audit as audit;
use kizuna_contract_compliance as compliance;
use kizuna_contract_conversation::{
    self as conversation, details, forums, group_dms, joining, search, settings, threads,
};
use kizuna_contract_directory::{self as directory, discover};
use kizuna_contract_identity::{people, preferences, presence, profiles, sessions, status};
use kizuna_contract_media as media;
use kizuna_contract_messaging::{
    self as messaging, drafts, edits, held, pins, reactions, saved, scheduled,
    search as message_search, stats, typing,
};
use kizuna_contract_readstate as readstate;

/// One scenario: what it is called, the commands it is about, and what it
/// does with a fresh world.
#[derive(Clone, Copy)]
pub struct Scenario {
    pub name: &'static str,
    /// The commands it checks, by their wire names ([`COMMANDS`]).
    pub covers: &'static [&'static str],
    pub run: fn(&mut dyn World) -> Result<(), Failure>,
}

/// Every scenario, in the order they run.
#[must_use]
pub fn scenarios() -> Vec<Scenario> {
    scenarios::all()
}

/// Every command the client speaks to a server, by its wire name: each
/// must be sent by some scenario.
pub const COMMANDS: [&str; 124] = [
    "gateway.ping",
    sessions::FETCH_SESSIONS,
    sessions::REVOKE_SESSION,
    profiles::FETCH_PROFILES,
    preferences::FETCH_PREFERENCES,
    preferences::UPDATE_PREFERENCES,
    profiles::UPDATE_PROFILE,
    status::SET_STATUS,
    preferences::UPDATE_LAYOUT,
    presence::SET_PRESENCE,
    presence::SUBSCRIBE_PRESENCE,
    people::SEARCH_PEOPLE,
    directory::FETCH_MY_WORKSPACES,
    directory::CREATE_WORKSPACE,
    directory::UPDATE_WORKSPACE,
    directory::TRANSFER_OWNERSHIP,
    directory::REORDER_WORKSPACES,
    directory::LEAVE_WORKSPACE,
    directory::KICK_MEMBER,
    directory::FETCH_MEMBERS,
    directory::CREATE_INVITE,
    directory::FETCH_INVITES,
    directory::REVOKE_INVITE,
    directory::ACCEPT_INVITE,
    directory::INVITE_MEMBERS,
    directory::FETCH_MY_INVITES,
    directory::DECLINE_INVITE,
    discover::DISCOVER_WORKSPACES,
    discover::PREVIEW_WORKSPACE,
    discover::JOIN_WORKSPACE,
    discover::SET_DISCOVER_HIDDEN,
    discover::FETCH_DISCOVER_HIDDEN,
    conversation::FETCH_CHANNELS,
    conversation::CREATE_CHANNEL,
    conversation::CREATE_CATEGORY,
    settings::UPDATE_CHANNEL,
    settings::ARCHIVE_CHANNEL,
    joining::BROWSE_CHANNELS,
    joining::JOIN_CHANNEL,
    joining::LEAVE_CHANNEL,
    joining::HIDE_CHANNEL,
    details::FETCH_CHANNEL_DETAILS,
    conversation::FETCH_COMMON_CHANNELS,
    search::SEARCH_CHANNELS,
    conversation::OPEN_DM,
    conversation::FETCH_DMS,
    group_dms::ADD_TO_GROUP_DM,
    group_dms::RENAME_GROUP_DM,
    group_dms::LEAVE_GROUP_DM,
    threads::CREATE_THREAD,
    threads::SET_THREAD_FOLLOWING,
    threads::FETCH_FOLLOWED_THREADS,
    threads::FETCH_THREADS,
    forums::FETCH_FORUM_POSTS,
    forums::SET_FORUM_TAGS,
    forums::UPDATE_FORUM_POST,
    messaging::SUBSCRIBE_CHANNELS,
    messaging::SEND_MESSAGE,
    messaging::FETCH_HISTORY,
    messaging::FETCH_CHANNEL_DELTAS,
    edits::EDIT_MESSAGE,
    edits::DELETE_MESSAGE,
    edits::FETCH_REVISIONS,
    reactions::ADD_REACTION,
    reactions::REMOVE_REACTION,
    reactions::FETCH_REACTIONS,
    pins::PIN_MESSAGE,
    pins::UNPIN_MESSAGE,
    pins::FETCH_PINS,
    saved::SET_SAVED,
    saved::FETCH_SAVED,
    scheduled::SCHEDULE_MESSAGE,
    scheduled::RESCHEDULE_MESSAGE,
    scheduled::CANCEL_SCHEDULED_MESSAGE,
    scheduled::FETCH_SCHEDULED,
    held::FETCH_HELD_MESSAGES,
    held::REVIEW_HELD_MESSAGE,
    typing::START_TYPING,
    drafts::UPDATE_DRAFT,
    drafts::FETCH_DRAFTS,
    drafts::FETCH_DRAFT,
    stats::FETCH_WORKSPACE_STATS,
    message_search::SEARCH_MESSAGES,
    readstate::MARK_READ,
    readstate::FETCH_READ_STATES,
    readstate::FETCH_NOTIFICATIONS,
    readstate::SET_NOTIFICATIONS_READ,
    readstate::FETCH_NOTIFICATION_PREFS,
    readstate::SET_NOTIFICATION_PREFS,
    media::BEGIN_UPLOAD,
    media::BEGIN_PREVIEW,
    media::BEGIN_PICTURE,
    media::CANCEL_UPLOAD,
    media::AUTHORIZE_DOWNLOADS,
    media::FETCH_CHANNEL_FILES,
    access::FETCH_ROLES,
    roles::CREATE_ROLE,
    roles::UPDATE_ROLE,
    roles::REORDER_ROLES,
    roles::DELETE_ROLE,
    roles::SET_MEMBER_ROLES,
    roles::GRANT,
    roles::REVOKE,
    access::SET_CHANNEL_ACCESS,
    access::REMOVE_CHANNEL_ACCESS,
    channel_access::FETCH_CHANNEL_ACCESS,
    channel_access::MUTE_MEMBER,
    channel_access::UNMUTE_MEMBER,
    moderation::BAN_MEMBER,
    moderation::UNBAN_MEMBER,
    moderation::TIMEOUT_MEMBER,
    moderation::END_TIMEOUT,
    moderation::FETCH_BANS,
    moderation::FETCH_AUTOMOD_RULES,
    moderation::UPDATE_AUTOMOD,
    permissions::FETCH_EFFECTIVE_PERMISSIONS,
    screening::FETCH_RULES_SCREENING,
    screening::UPDATE_RULES_SCREENING,
    screening::AGREE_TO_RULES,
    audit::FETCH_AUDIT_EVENTS,
    compliance::REQUEST_DATA_EXPORT,
    compliance::FETCH_DATA_REQUESTS,
    compliance::REQUEST_ACCOUNT_ERASURE,
    compliance::CANCEL_ACCOUNT_ERASURE,
];

/// `command`'s wire name. Every variant is named here, so a new command
/// fails to compile until it is (and, through [`COMMANDS`], until a
/// scenario sends it).
#[must_use]
pub fn command_name(command: &Command) -> &'static str {
    match command {
        Command::Ping => "gateway.ping",
        Command::Identity(c) => match c {
            IdentityCommand::FetchSessions => sessions::FETCH_SESSIONS,
            IdentityCommand::RevokeSessions(_) => sessions::REVOKE_SESSION,
            IdentityCommand::FetchProfiles { .. } => profiles::FETCH_PROFILES,
            IdentityCommand::FetchPreferences => preferences::FETCH_PREFERENCES,
            IdentityCommand::UpdatePreferences(_) => preferences::UPDATE_PREFERENCES,
            IdentityCommand::UpdateProfile(_) => profiles::UPDATE_PROFILE,
            IdentityCommand::SetStatus(_) => status::SET_STATUS,
            IdentityCommand::UpdateLayout(_) => preferences::UPDATE_LAYOUT,
            IdentityCommand::SetPresence(_) => presence::SET_PRESENCE,
            IdentityCommand::SubscribePresence { .. } => presence::SUBSCRIBE_PRESENCE,
            IdentityCommand::SearchPeople { .. } => people::SEARCH_PEOPLE,
        },
        Command::Directory(c) => match c {
            DirectoryCommand::FetchMyWorkspaces => directory::FETCH_MY_WORKSPACES,
            DirectoryCommand::CreateWorkspace { .. } => directory::CREATE_WORKSPACE,
            DirectoryCommand::UpdateWorkspace(_) => directory::UPDATE_WORKSPACE,
            DirectoryCommand::TransferOwnership { .. } => directory::TRANSFER_OWNERSHIP,
            DirectoryCommand::ReorderWorkspaces { .. } => directory::REORDER_WORKSPACES,
            DirectoryCommand::LeaveWorkspace { .. } => directory::LEAVE_WORKSPACE,
            DirectoryCommand::KickMember { .. } => directory::KICK_MEMBER,
            DirectoryCommand::FetchMembers(_) => directory::FETCH_MEMBERS,
            DirectoryCommand::CreateInvite { .. } => directory::CREATE_INVITE,
            DirectoryCommand::FetchInvites { .. } => directory::FETCH_INVITES,
            DirectoryCommand::RevokeInvite { .. } => directory::REVOKE_INVITE,
            DirectoryCommand::AcceptInvite { .. } => directory::ACCEPT_INVITE,
            DirectoryCommand::InviteMembers { .. } => directory::INVITE_MEMBERS,
            DirectoryCommand::FetchMyInvites => directory::FETCH_MY_INVITES,
            DirectoryCommand::DeclineInvite { .. } => directory::DECLINE_INVITE,
            DirectoryCommand::DiscoverWorkspaces(_) => discover::DISCOVER_WORKSPACES,
            DirectoryCommand::PreviewWorkspace { .. } => discover::PREVIEW_WORKSPACE,
            DirectoryCommand::JoinWorkspace { .. } => discover::JOIN_WORKSPACE,
            DirectoryCommand::SetDiscoverHidden { .. } => discover::SET_DISCOVER_HIDDEN,
            DirectoryCommand::FetchDiscoverHidden { .. } => discover::FETCH_DISCOVER_HIDDEN,
        },
        Command::Conversation(c) => match c {
            ConversationCommand::FetchChannels { .. } => conversation::FETCH_CHANNELS,
            ConversationCommand::CreateChannel { .. } => conversation::CREATE_CHANNEL,
            ConversationCommand::CreateCategory { .. } => conversation::CREATE_CATEGORY,
            ConversationCommand::UpdateChannel(_) => settings::UPDATE_CHANNEL,
            ConversationCommand::ArchiveChannel { .. } => settings::ARCHIVE_CHANNEL,
            ConversationCommand::BrowseChannels { .. } => joining::BROWSE_CHANNELS,
            ConversationCommand::JoinChannel { .. } => joining::JOIN_CHANNEL,
            ConversationCommand::LeaveChannel { .. } => joining::LEAVE_CHANNEL,
            ConversationCommand::HideChannel { .. } => joining::HIDE_CHANNEL,
            ConversationCommand::FetchChannelDetails { .. } => details::FETCH_CHANNEL_DETAILS,
            ConversationCommand::FetchCommonChannels { .. } => conversation::FETCH_COMMON_CHANNELS,
            ConversationCommand::SearchChannels { .. } => search::SEARCH_CHANNELS,
            ConversationCommand::OpenDm { .. } => conversation::OPEN_DM,
            ConversationCommand::FetchDms(_) => conversation::FETCH_DMS,
            ConversationCommand::AddToGroupDm { .. } => group_dms::ADD_TO_GROUP_DM,
            ConversationCommand::RenameGroupDm { .. } => group_dms::RENAME_GROUP_DM,
            ConversationCommand::LeaveGroupDm { .. } => group_dms::LEAVE_GROUP_DM,
            ConversationCommand::CreateThread { .. } => threads::CREATE_THREAD,
            ConversationCommand::SetThreadFollowing { .. } => threads::SET_THREAD_FOLLOWING,
            ConversationCommand::FetchFollowedThreads(_) => threads::FETCH_FOLLOWED_THREADS,
            ConversationCommand::FetchThreads { .. } => threads::FETCH_THREADS,
            ConversationCommand::FetchForumPosts(_) => forums::FETCH_FORUM_POSTS,
            ConversationCommand::SetForumTags { .. } => forums::SET_FORUM_TAGS,
            ConversationCommand::UpdateForumPost(_) => forums::UPDATE_FORUM_POST,
        },
        Command::Messaging(c) => messaging_name(c),
        Command::ReadState(c) => readstate_name(c),
        Command::Media(c) => media_name(c),
        Command::Access(c) => access_name(c),
        Command::Audit(c) => compliance_names::audit_name(c),
        Command::Compliance(c) => compliance_names::compliance_name(c),
    }
}

fn messaging_name(command: &MessagingCommand) -> &'static str {
    use MessagingCommand as C;
    match command {
        C::SubscribeChannels { .. } => messaging::SUBSCRIBE_CHANNELS,
        C::SendMessage { .. } => messaging::SEND_MESSAGE,
        C::FetchHistory { .. } => messaging::FETCH_HISTORY,
        C::FetchChannelDeltas { .. } => messaging::FETCH_CHANNEL_DELTAS,
        C::EditMessage { .. } => edits::EDIT_MESSAGE,
        C::DeleteMessage { .. } => edits::DELETE_MESSAGE,
        C::FetchRevisions(_) => edits::FETCH_REVISIONS,
        C::AddReaction { .. } => reactions::ADD_REACTION,
        C::RemoveReaction { .. } => reactions::REMOVE_REACTION,
        C::FetchReactions(_) => reactions::FETCH_REACTIONS,
        C::PinMessage { .. } => pins::PIN_MESSAGE,
        C::UnpinMessage { .. } => pins::UNPIN_MESSAGE,
        C::FetchPins { .. } => pins::FETCH_PINS,
        C::SetSaved(_) => saved::SET_SAVED,
        C::FetchSaved(_) => saved::FETCH_SAVED,
        C::ScheduleMessage { .. } => scheduled::SCHEDULE_MESSAGE,
        C::RescheduleMessage { .. } => scheduled::RESCHEDULE_MESSAGE,
        C::CancelScheduledMessage { .. } => scheduled::CANCEL_SCHEDULED_MESSAGE,
        C::FetchScheduled => scheduled::FETCH_SCHEDULED,
        C::FetchHeldMessages(_) => held::FETCH_HELD_MESSAGES,
        C::ReviewHeldMessage { .. } => held::REVIEW_HELD_MESSAGE,
        C::StartTyping { .. } => typing::START_TYPING,
        C::UpdateDraft(_) => drafts::UPDATE_DRAFT,
        C::FetchDrafts => drafts::FETCH_DRAFTS,
        C::FetchDraft { .. } => drafts::FETCH_DRAFT,
        C::FetchWorkspaceStats { .. } => stats::FETCH_WORKSPACE_STATS,
        C::SearchMessages(_) => message_search::SEARCH_MESSAGES,
    }
}

fn readstate_name(command: &ReadStateCommand) -> &'static str {
    use ReadStateCommand as C;
    match command {
        C::MarkRead { .. } => readstate::MARK_READ,
        C::FetchReadStates { .. } => readstate::FETCH_READ_STATES,
        C::FetchNotifications(_) => readstate::FETCH_NOTIFICATIONS,
        C::SetNotificationsRead { .. } => readstate::SET_NOTIFICATIONS_READ,
        C::FetchNotificationPrefs => readstate::FETCH_NOTIFICATION_PREFS,
        C::SetNotificationPrefs(_) => readstate::SET_NOTIFICATION_PREFS,
    }
}

fn media_name(command: &MediaCommand) -> &'static str {
    use MediaCommand as C;
    match command {
        C::BeginUpload { .. } => media::BEGIN_UPLOAD,
        C::BeginPreview(_) => media::BEGIN_PREVIEW,
        C::BeginPicture(_) => media::BEGIN_PICTURE,
        C::CancelUpload { .. } => media::CANCEL_UPLOAD,
        C::AuthorizeDownloads { .. } => media::AUTHORIZE_DOWNLOADS,
        C::FetchChannelFiles(_) => media::FETCH_CHANNEL_FILES,
    }
}

fn access_name(command: &AccessCommand) -> &'static str {
    use AccessCommand as C;
    match command {
        C::FetchRoles { .. } => access::FETCH_ROLES,
        C::CreateRole(_) => roles::CREATE_ROLE,
        C::UpdateRole(_) => roles::UPDATE_ROLE,
        C::ReorderRoles { .. } => roles::REORDER_ROLES,
        C::DeleteRole { .. } => roles::DELETE_ROLE,
        C::SetMemberRoles { .. } => roles::SET_MEMBER_ROLES,
        C::Grant(_) => roles::GRANT,
        C::Revoke { .. } => roles::REVOKE,
        C::SetChannelAccess { .. } | C::AddToChannel { .. } => access::SET_CHANNEL_ACCESS,
        C::RemoveChannelAccess { .. } => access::REMOVE_CHANNEL_ACCESS,
        C::FetchChannelAccess { .. } => channel_access::FETCH_CHANNEL_ACCESS,
        C::MuteMember { .. } => channel_access::MUTE_MEMBER,
        C::UnmuteMember { .. } => channel_access::UNMUTE_MEMBER,
        C::BanMember { .. } => moderation::BAN_MEMBER,
        C::UnbanMember { .. } => moderation::UNBAN_MEMBER,
        C::TimeoutMember { .. } => moderation::TIMEOUT_MEMBER,
        C::EndTimeout { .. } => moderation::END_TIMEOUT,
        C::FetchBans(_) => moderation::FETCH_BANS,
        C::FetchAutomodRules { .. } => moderation::FETCH_AUTOMOD_RULES,
        C::UpdateAutomod(_) => moderation::UPDATE_AUTOMOD,
        C::FetchEffectivePermissions { .. } => permissions::FETCH_EFFECTIVE_PERMISSIONS,
        C::FetchRulesScreening { .. } => screening::FETCH_RULES_SCREENING,
        C::UpdateRulesScreening(_) => screening::UPDATE_RULES_SCREENING,
        C::AgreeToRules { .. } => screening::AGREE_TO_RULES,
    }
}

/// What a run found: each scenario's result, and which commands were sent.
#[derive(Debug)]
pub struct Report {
    /// "mock", "server".
    pub backend: String,
    pub results: Vec<(&'static str, Result<(), Failure>)>,
    /// Every command [`World::me`] sent, by wire name.
    pub sent: BTreeSet<&'static str>,
}

impl Report {
    /// The scenarios that failed, with why.
    #[must_use]
    pub fn failures(&self) -> Vec<(&'static str, &Failure)> {
        self.results
            .iter()
            .filter_map(|(name, r)| r.as_ref().err().map(|f| (*name, f)))
            .collect()
    }

    /// The commands in [`COMMANDS`] no scenario sent.
    #[must_use]
    pub fn unsent(&self) -> Vec<&'static str> {
        COMMANDS
            .iter()
            .filter(|c| !self.sent.contains(*c))
            .copied()
            .collect()
    }

    /// Panics, naming every failure and every command no scenario sent.
    ///
    /// # Panics
    /// When a scenario failed or a command went unsent.
    pub fn assert_passed(&self) {
        let failures = self.failures();
        let unsent = self.unsent();
        if failures.is_empty() && unsent.is_empty() {
            return;
        }
        let mut why = format!(
            "conformance on the {}: {} of {} scenarios failed",
            self.backend,
            failures.len(),
            self.results.len()
        );
        for (name, failure) in failures {
            why.push_str(&format!("\n  {name}: {failure}"));
        }
        if !unsent.is_empty() {
            why.push_str(&format!("\n  no scenario sent: {}", unsent.join(", ")));
        }
        panic!("{why}");
    }
}

/// Runs every scenario on a fresh world from `open`, keeping going after a
/// failure (or a panic) so one run names them all.
pub fn run_all(backend: &str, open: &mut dyn FnMut() -> Result<Box<dyn World>, Failure>) -> Report {
    let mut report = Report {
        backend: backend.to_owned(),
        results: Vec::new(),
        sent: BTreeSet::new(),
    };
    for scenario in scenarios() {
        let result = catch_unwind(AssertUnwindSafe(|| {
            let mut world = open()?;
            let result = (scenario.run)(world.as_mut());
            report.sent.extend(world.me().sent().iter().copied());
            result
        }))
        .unwrap_or_else(|panic| {
            let why = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_else(|| "a panic".to_owned());
            Err(Failure::new(format!("panicked: {why}")))
        });
        report.results.push((scenario.name, result));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_is_named_once_and_covered_by_a_scenario() {
        let names: BTreeSet<&str> = COMMANDS.iter().copied().collect();
        assert_eq!(names.len(), COMMANDS.len(), "each named once");
        let covered: BTreeSet<&str> = scenarios()
            .iter()
            .flat_map(|s| s.covers.iter().copied())
            .collect();
        let missing: Vec<&str> = names.difference(&covered).copied().collect();
        assert!(missing.is_empty(), "no scenario covers {missing:?}");
        let unknown: Vec<&str> = covered.difference(&names).copied().collect();
        assert!(unknown.is_empty(), "not commands: {unknown:?}");
        let scenario_names: BTreeSet<&str> = scenarios().iter().map(|s| s.name).collect();
        assert_eq!(scenario_names.len(), scenarios().len(), "names unique");
    }
}
