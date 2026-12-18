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
            Kind::NotRetried,
        ),
        (requests::delete_message(general, m), Kind::NotRetried),
        (
            requests::react(general, m, "👍".into(), true),
            Kind::NotRetried,
        ),
        (
            requests::react(general, m, "👍".into(), false),
            Kind::NotRetried,
        ),
        (requests::pin(general, m, true), Kind::NotRetried),
        (requests::pin(general, m, false), Kind::NotRetried),
        (requests::set_saved(saved), Kind::NotRetried),
        (
            requests::schedule(general, "hi".into(), 1),
            Kind::NotRetried,
        ),
        (requests::reschedule(later, 1), Kind::NotRetried),
        (requests::cancel_scheduled(later), Kind::NotRetried),
        (
            requests::review_held(held, true, String::new()),
            Kind::NotRetried,
        ),
        (requests::start_typing(general), Kind::NotRetried),
        (requests::update_draft(draft), Kind::NotRetried),
    ]
}

/// Read state's (C23): queries read only; the rest not again by
/// themselves (the gateway doesn't key them).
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
            Kind::NotRetried,
        ),
        (
            r::set_notifications_read(NotificationTarget::All, true),
            Kind::NotRetried,
        ),
        (
            r::set_notification_prefs(NotificationPrefs::default()),
            Kind::NotRetried,
        ),
    ]
}
