//! Each command's kind, by context.

use kizuna_client_core::backend::{ChannelKind, PreferencesPatch, RevokeTarget, SendOptions};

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
        (
            requests::send_message(general, "hi".into(), SendOptions::default()),
            Kind::Keyed,
        ),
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
            requests::create_channel(
                team,
                "x".into(),
                ChannelKind::Text,
                None,
                String::new(),
                false,
                Vec::new(),
            ),
            Kind::Keyed,
        ),
        (requests::create_category(team, "x".into()), Kind::Keyed),
        (requests::subscribe(vec![general]), Kind::LatestWins),
        (
            requests::update_preferences(PreferencesPatch::default()),
            Kind::LatestWins,
        ),
    ];
    let rows = rows
        .into_iter()
        .chain(c19_rows(team))
        .chain(c21_rows(team, general))
        .chain(c22_rows(team, general))
        .chain(c23_rows(general));
    for (command, want) in rows {
        assert_eq!(kind(&command), want, "{command:?}");
        assert_eq!(
            latest(&command).is_some(),
            want == Kind::LatestWins,
            "{command:?}"
        );
    }
    assert_eq!(
        sends_to(&requests::send_message(
            general,
            "hi".into(),
            SendOptions::default()
        )),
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
            Kind::SetState,
        ),
        (
            requests::set_status(CustomStatus::default()),
            Kind::SetState,
        ),
        (
            requests::update_layout(LayoutPatch::default()),
            Kind::SetState,
        ),
        (
            requests::set_presence(PresenceChange::default()),
            Kind::SetState,
        ),
        (
            requests::update_workspace(WorkspaceChange::of(team)),
            Kind::SetState,
        ),
        (requests::transfer_ownership(team, ada), Kind::NotRetried),
        (requests::leave_workspace(team), Kind::NotRetried),
        (
            requests::kick_member(team, ada, String::new()),
            Kind::NotRetried,
        ),
        (requests::invite_members(team, vec![ada]), Kind::NotRetried),
        (requests::decline_invite("c".into()), Kind::SetState),
        (requests::set_discover_hidden(team, true), Kind::SetState),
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
            Kind::SetState,
        ),
        (requests::join_channel(general), Kind::SetState),
        (requests::leave_channel(general), Kind::NotRetried),
        (requests::hide_channel(general, true), Kind::SetState),
        (requests::open_dm(vec![ada]), Kind::NotRetried),
        (
            requests::add_to_group_dm(general, vec![ada]),
            Kind::NotRetried,
        ),
        (
            requests::rename_group_dm(general, String::new()),
            Kind::SetState,
        ),
        (requests::leave_group_dm(general), Kind::NotRetried),
        (requests::create_thread(general, root), Kind::NotRetried),
        (
            requests::set_thread_following(general, false),
            Kind::SetState,
        ),
        (
            requests::set_forum_tags(general, Vec::new()),
            Kind::NotRetried,
        ),
        (
            requests::update_forum_post(ForumPostChange::of(general)),
            Kind::SetState,
        ),
    ]
}

/// Messaging's (C22): queries read only; every change but a send not
/// again by itself (the gateway keys only `send_message`).
fn c22_rows(
    team: kizuna_client_core::backend::WorkspaceId,
    general: ChannelId,
) -> Vec<(Command, Kind)> {
    use kizuna_client_core::backend::{
        DraftChange, HeldQuery, ReactorsQuery, RevisionsQuery, SavedChange, SavedQuery, SearchQuery,
    };
    let m = kizuna_client_core::backend::Id::from_u128(4);
    let later = kizuna_client_core::backend::Id::from_u128(5);
    let held = kizuna_client_core::backend::Id::from_u128(6);
    let revisions = RevisionsQuery {
        channel: general,
        message: m,
        before: None,
        limit: 0,
    };
    let reactors = ReactorsQuery {
        channel: general,
        message: m,
        emoji: "👍".into(),
        after: None,
        limit: 0,
    };
    let saved = SavedChange {
        channel: general,
        message: m,
        saved: true,
        remind_at_ms: None,
        done: false,
    };
    let held_page = HeldQuery {
        workspace: team,
        after: None,
        limit: 0,
    };
    let draft = DraftChange {
        channel: general,
        update: vec![1],
        replaces_seq: 0,
        clear: false,
    };
    let search = SearchQuery {
        query: "hi".into(),
        workspace: None,
        limit: 0,
        cursor: String::new(),
    };
    vec![
        (requests::channel_deltas(Vec::new()), Kind::ReadOnly),
        (requests::revisions(revisions), Kind::ReadOnly),
        (requests::reactors(reactors), Kind::ReadOnly),
        (requests::pins(general), Kind::ReadOnly),
        (requests::saved(SavedQuery::default()), Kind::ReadOnly),
        (requests::scheduled(), Kind::ReadOnly),
        (requests::held(held_page), Kind::ReadOnly),
        (requests::drafts(), Kind::ReadOnly),
        (requests::draft(general, 0), Kind::ReadOnly),
        (requests::workspace_stats(team), Kind::ReadOnly),
        (requests::search_messages(search), Kind::ReadOnly),
        (
            requests::edit_message(general, m, "hi".into(), None),
            Kind::SetState,
        ),
        (requests::delete_message(general, m), Kind::NotRetried),
        (
            requests::react(general, m, "👍".into(), true),
            Kind::SetState,
        ),
        (
            requests::react(general, m, "👍".into(), false),
            Kind::SetState,
        ),
        (requests::pin(general, m, true), Kind::SetState),
        (requests::pin(general, m, false), Kind::SetState),
        (requests::set_saved(saved), Kind::SetState),
        (
            requests::schedule(general, "hi".into(), None, 1),
            Kind::NotRetried,
        ),
        (requests::reschedule(later, 1), Kind::NotRetried),
        (requests::cancel_scheduled(later), Kind::NotRetried),
        (
            requests::review_held(held, true, String::new()),
            Kind::NotRetried,
        ),
        (requests::start_typing(general), Kind::NotRetried),
        (requests::update_draft(draft.clone()), Kind::NotRetried),
        (
            requests::update_draft(DraftChange {
                update: Vec::new(),
                clear: true,
                ..draft
            }),
            Kind::SetState,
        ),
    ]
}

/// Read state's (C23): queries read only; marks, preferences and
/// notifications read by id or channel set a state (owner D11); every
/// notification read at once would take in ones that came meanwhile.
fn c23_rows(general: ChannelId) -> Vec<(Command, Kind)> {
    use crate::requests::readstate as r;
    use kizuna_client_core::backend::{
        NotificationPrefs, NotificationTarget, NotificationsQuery, ReadMark,
    };
    vec![
        (r::fetch_read_states(), Kind::ReadOnly),
        (
            r::fetch_notifications(NotificationsQuery::default()),
            Kind::ReadOnly,
        ),
        (r::fetch_notification_prefs(), Kind::ReadOnly),
        (
            r::mark_read(vec![ReadMark {
                channel: general,
                seq: 1,
            }]),
            Kind::SetState,
        ),
        (
            r::set_notifications_read(NotificationTarget::All, true),
            Kind::NotRetried,
        ),
        (
            r::set_notification_prefs(NotificationPrefs::default()),
            Kind::SetState,
        ),
        (
            r::set_notifications_read(NotificationTarget::Channel(general), true),
            Kind::NotRetried,
        ),
    ]
}

/// A set-state command names the state it sets, and opposite commands
/// name the same one, so the newer supersedes the older (`retrying`).
#[test]
fn opposite_commands_name_the_same_state() {
    let (general, m) = (
        kizuna_client_core::backend::Id::from_u128(2),
        kizuna_client_core::backend::Id::from_u128(3),
    );
    let pairs = [
        (
            requests::react(general, m, "👍".into(), true),
            requests::react(general, m, "👍".into(), false),
        ),
        (
            requests::pin(general, m, true),
            requests::pin(general, m, false),
        ),
        (
            requests::join_channel(general),
            requests::leave_channel(general),
        ),
    ];
    for (on, off) in pairs {
        assert!(target(&on).is_some(), "{on:?}");
        assert_eq!(target(&on), target(&off), "{on:?}");
    }
    assert_ne!(
        target(&requests::react(general, m, "👍".into(), true)),
        target(&requests::react(general, m, "🎉".into(), true)),
        "each emoji its own"
    );
    assert_eq!(
        target(&crate::requests::readstate::mark_read(Vec::new())),
        None,
        "read marks only move forward"
    );
}

/// D11 notifications: each id is its own state, so marking one read never
/// stops another held from going again; a sweep (all of them, or a
/// conversation's) supersedes any held.
#[test]
fn notification_marks_are_per_id_and_a_sweep_supersedes_them() {
    use crate::requests::readstate as r;
    use kizuna_client_core::backend::{Id, NotificationTarget};

    let (a, b, general) = (Id::from_u128(7), Id::from_u128(8), Id::from_u128(2));
    let ids = |ids: Vec<_>| {
        target(&r::set_notifications_read(
            NotificationTarget::Ids(ids),
            true,
        ))
        .unwrap()
    };
    assert!(ids(vec![a]).supersedes(&ids(vec![b, a])));
    assert!(!ids(vec![a]).supersedes(&ids(vec![b])));
    let all = target(&r::set_notifications_read(NotificationTarget::All, true)).unwrap();
    let channel = target(&r::set_notifications_read(
        NotificationTarget::Channel(general),
        true,
    ))
    .unwrap();
    assert!(all.supersedes(&ids(vec![a])));
    assert!(channel.supersedes(&ids(vec![b])));
    assert!(!ids(vec![a]).supersedes(&all));
}
