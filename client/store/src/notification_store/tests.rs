//! The notification store's tests.

use kizuna_client_core::backend::{
    ApiError, DndSchedule, ErrorCode, Level, LevelPref, NotificationPref, NotificationsPage,
    PrefScope,
};

use super::*;
use crate::test_id as id;

fn note(name: &str, kind: NotificationKind, at_ms: i64, read: bool) -> Notification {
    Notification {
        id: id(name),
        kind,
        workspace: Some(id("w")),
        channel: id("general"),
        message: id(name),
        actor: id("kai"),
        emoji: String::new(),
        created_at_ms: at_ms,
        read,
        text: "Over to you.".into(),
        unreadable: false,
    }
}

fn counts(mentions: u32, replies: u32, reactions: u32) -> InboxCounts {
    InboxCounts {
        all: mentions + replies + reactions,
        mentions,
        replies,
        reactions,
    }
}

fn page(rows: Vec<Notification>, more: bool, unread: InboxCounts) -> Result<Reply, BackendError> {
    Ok(Reply::ReadState(ReadStateReply::Notifications(
        NotificationsPage {
            notifications: rows,
            more,
            unread,
        },
    )))
}

fn loaded() -> Notifications {
    let mut n = Notifications::default();
    assert!(n.asked(1, &Notifications::first_page(None)));
    let rows = vec![
        note("b", NotificationKind::Mention, 20, false),
        note("a", NotificationKind::Reply, 10, true),
    ];
    assert!(n.replied(1, &page(rows, true, counts(1, 0, 0))).inbox);
    n
}

#[test]
fn the_inbox_loads_a_page_at_a_time() {
    let mut n = loaded();
    assert!(n.loaded() && n.wanted() && n.more());
    assert_eq!(n.inbox_unread_count(None), 1);
    assert_eq!(n.inbox_unread_count(Some(NotificationKind::Reply)), 0);
    let next = n.next_page().expect("more follow");
    assert_eq!(next.before, Some(id("a")));
    n.asked(2, &next);
    assert_eq!(n.next_page(), None, "one on its way");
    let older = vec![
        note("a", NotificationKind::Reply, 10, true),
        note("z", NotificationKind::Reaction, 5, true),
    ];
    n.replied(2, &page(older, false, counts(1, 0, 0)));
    let names: Vec<_> = n.rows().iter().map(|r| r.id).collect();
    assert_eq!(names, vec![id("b"), id("a"), id("z")], "none twice");
    assert_eq!(n.next_page(), None, "the end");

    // Another tab starts again, from nothing: the rows were the old tab's.
    assert!(n.asked(
        3,
        &Notifications::first_page(Some(NotificationKind::Mention)),
    ));
    assert!(n.rows().is_empty() && !n.loaded() && !n.more());
    let failed = Err(ApiError::new(ErrorCode::Unavailable, "Try again.").into());
    assert!(n.replied(3, &failed).inbox);
    assert_eq!(n.error(), Some("Try again."));
    assert_eq!(n.tab(), Some(NotificationKind::Mention));
}

#[test]
fn the_same_tab_again_keeps_its_rows_until_answered() {
    let mut n = loaded();
    n.asked(2, &Notifications::first_page(None));
    assert_eq!(n.rows().len(), 2, "a reconnect's first page");
    assert!(n.loaded() && n.fetching());
}

#[test]
fn new_ones_go_on_top_of_their_tab_and_count() {
    let mut n = loaded();
    let new = note("c", NotificationKind::Reaction, 30, false);
    let created = Push::ReadState(ReadStatePush::NotificationCreated(Box::new(new.clone())));
    assert!(n.pushed(&created).inbox);
    assert_eq!(n.rows().first(), Some(&new));
    assert_eq!(n.unread(), counts(1, 0, 1));
    assert!(!n.pushed(&created).inbox, "once");

    let mut mentions = Notifications::default();
    mentions.asked(
        1,
        &Notifications::first_page(Some(NotificationKind::Mention)),
    );
    mentions.replied(1, &page(Vec::new(), false, counts(0, 0, 0)));
    mentions.pushed(&created);
    assert!(mentions.rows().is_empty(), "not this tab's");
    assert_eq!(mentions.inbox_unread_count(None), 1, "still counted");
}

#[test]
fn read_unread_and_taken_away_change_in_place() {
    let mut n = loaded();
    let all_read = NotificationsUpdated {
        all: true,
        read: true,
        unread: Some(counts(0, 0, 0)),
        ..NotificationsUpdated::default()
    };
    let answer = Ok(Reply::ReadState(ReadStateReply::NotificationsUpdated(
        all_read,
    )));
    assert!(n.replied(9, &answer).inbox);
    assert!(n.rows().iter().all(|r| r.read));
    assert_eq!(n.inbox_unread_count(None), 0);

    let unread_one = NotificationsUpdated {
        ids: vec![id("a")],
        read: false,
        ..NotificationsUpdated::default()
    };
    n.pushed(&Push::ReadState(ReadStatePush::NotificationsUpdated(
        unread_one,
    )));
    assert_eq!(n.unread(), counts(0, 1, 0), "counted from the rows");
    let removed = NotificationsUpdated {
        removed: vec![id("a")],
        ..NotificationsUpdated::default()
    };
    n.pushed(&Push::ReadState(ReadStatePush::NotificationsUpdated(
        removed,
    )));
    assert_eq!(n.rows().len(), 1);
    assert_eq!(n.unread(), counts(0, 0, 0));
}

fn prefs_loaded(prefs: NotificationPrefs) -> Notifications {
    let mut n = Notifications::default();
    assert!(n.asked_prefs(4));
    let answer = Ok(Reply::ReadState(ReadStateReply::NotificationPrefs(prefs)));
    assert!(n.replied(4, &answer).prefs);
    n
}

#[test]
fn preferences_load_apply_and_mute() {
    let mut n = prefs_loaded(NotificationPrefs::default());
    assert!(n.prefs_loaded() && n.prefs_wanted() && !n.prefs_fetching());
    assert!(!n.channel_muted(id("general"), Some(id("w")), 0));

    let set = NotificationPrefs {
        mutes: vec![NotificationPref {
            scope: PrefScope::Channel(id("general")),
            muted: true,
            muted_until_ms: 1_000,
        }],
        levels: vec![LevelPref {
            scope: PrefScope::Workspace(id("w")),
            level: Level::Nothing,
        }],
        ..NotificationPrefs::default()
    };
    let answer = Ok(Reply::ReadState(ReadStateReply::NotificationPrefsSet(set)));
    assert!(n.replied(5, &answer).prefs);
    assert!(n.channel_muted(id("general"), Some(id("w")), 500));
    assert!(
        n.channel_muted(id("random"), Some(id("w")), 0),
        "level nothing"
    );
    assert!(
        !n.channel_muted(id("dm"), None, 2_000),
        "no workspace, mute over"
    );

    let elsewhere = Push::ReadState(ReadStatePush::Prefs(NotificationPrefs::default()));
    assert!(n.pushed(&elsewhere).prefs);
    assert!(
        !n.channel_muted(id("random"), Some(id("w")), 0),
        "replaced whole"
    );
    assert!(n.clear().prefs);
    assert_eq!(n, Notifications::default());
    assert_eq!(n.clear(), Changed::default(), "nothing left");
}

fn alert(kind: AlertKind, channel: &str, urgent: bool) -> Alert {
    Alert {
        kind,
        workspace: Some(id("w")),
        channel: Some(id(channel)),
        message: Some(id("m")),
        seq: 2,
        actor: Some(id("kai")),
        emoji: String::new(),
        text: "Over to you.".into(),
        unreadable: false,
        notification: None,
        created_at_ms: 0,
        summary: None,
        urgent,
    }
}

#[test]
fn an_alert_shows_unless_this_device_holds_it() {
    let schedule = DndSchedule {
        enabled: true,
        from_minute: 22 * 60,
        to_minute: 7 * 60,
        days: 0b111_1111,
        urgent_bypass: true,
        timezone: "Asia/Tokyo".into(),
    };
    let n = prefs_loaded(NotificationPrefs {
        schedule: Some(schedule),
        ..NotificationPrefs::default()
    });
    // #random in the main pane, a thread of #design beside it.
    let open = [id("random"), id("design-thread")];
    let here = AlertContext {
        focused: &open,
        desktop: true,
        presence: None,
        now_ms: 0,
        local: Some(LocalTime {
            weekday: 2,
            minute: 12 * 60,
        }),
    };
    let mention = alert(AlertKind::Mention, "general", false);
    assert!(n.should_notify(&mention, &here));
    let off = AlertContext {
        desktop: false,
        ..here
    };
    assert!(!n.should_notify(&mention, &off), "off here");
    assert!(
        !n.should_notify(&alert(AlertKind::Mention, "random", false), &here),
        "open and focused"
    );
    assert!(
        !n.should_notify(&alert(AlertKind::Mention, "design-thread", false), &here),
        "the thread open beside it is focused too"
    );

    let night = AlertContext {
        local: Some(LocalTime {
            weekday: 2,
            minute: 23 * 60,
        }),
        ..here
    };
    assert!(n.dnd_active(None, 0, night.local));
    assert!(!n.should_notify(&mention, &night), "held");
    let urgent = alert(AlertKind::Mention, "general", true);
    assert!(n.should_notify(&urgent, &night), "urgent");

    let dnd = Presence {
        person: id("me"),
        state: PresenceState::Dnd,
        dnd_until_ms: Some(100),
        invisible: false,
    };
    assert!(n.dnd_active(Some(&dnd), 50, None));
    assert!(!n.dnd_active(Some(&dnd), 100, None), "over");
    let summary = Alert {
        kind: AlertKind::Summary,
        channel: None,
        ..mention
    };
    assert!(n.should_notify(&summary, &night));
}
