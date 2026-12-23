//! Mutes that end and the do not disturb schedule (G64, G156), headless: the header's bell is
//! drawn again when a timed mute ends, awake or after a sleep; choosing a level ends the timed
//! mute with it, from the header's menu and from the channel row's; the schedule has a toggle
//! for each day, and a Save that didn't go says so and keeps everything typed.

#![allow(clippy::unwrap_used)]

mod inbox_world;
mod support;

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use inbox_world::{answer_inbox, open_inbox};
use kizuna_client_core::backend::{
    Level, LevelPref, NotificationPref, NotificationPrefs, PrefScope, ReadStateCommand,
    ReadStatePush, ReadStateReply,
};
use kizuna_client_view::channel::Calendar;
use kizuna_client_view::inbox::words;
use kizuna_desktop::app_view::AppView;
use kizuna_feature_inbox::Clock;
use kizuna_session::{
    ApiError, BackendError, Command, CommandId, ErrorCode, Event, Push, Reply, Session, Status,
};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use support::world::{id, shell, shell_window};
use support::{NOW_MS, TestServer, activate, find, poke, snapshot, wait};

/// Half an hour from now.
const ENDS: i64 = NOW_MS + 30 * 60_000;

/// The app's clock stands at `unix_ms` (the test clock doesn't move it).
fn clock_at(unix_ms: i64, cx: &mut VisualTestContext) {
    let clock = Clock::fixed(unix_ms, Calendar::default(), "UTC");
    cx.update(|_, cx| kizuna_feature_inbox::set_clock(clock, cx));
}

/// #general is muted until [`ENDS`].
fn mute(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let prefs = NotificationPrefs {
        mutes: vec![NotificationPref {
            scope: PrefScope::Channel(id("general")),
            muted: true,
            muted_until_ms: ENDS,
        }],
        ..NotificationPrefs::default()
    };
    server.say(Event::Pushed(Push::ReadState(ReadStatePush::Prefs(prefs))));
    poke(session, cx);
}

/// The header draws `bell-off`.
fn bell_off(view: &Entity<AppView>, cx: &mut VisualTestContext) -> bool {
    let shell = shell(view, cx);
    shell.read_with(cx, |s, cx| s.bell(cx).read(cx).draws_muted())
}

fn focused(tree: &Snapshot) -> Option<&Node> {
    let nodes = tree.root.walk();
    nodes.into_iter().map(|(_, n)| n).find(|n| n.focused)
}

/// Presses `keys` until focus is on what `label` picks.
fn go_to(keys: &str, label: impl Fn(&str) -> bool, cx: &mut VisualTestContext) {
    for _ in 0..60 {
        let tree = snapshot(cx);
        let on = focused(&tree).and_then(|n| n.label.as_deref());
        if on.is_some_and(&label) {
            return;
        }
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
    }
    panic!("{keys} never reached it:\n{}", snapshot(cx).root.outline());
}

/// The changes to the notification settings sent so far.
fn changes(server: &TestServer) -> Vec<(CommandId, NotificationPrefs)> {
    server
        .all_sent(|c| {
            matches!(
                c,
                Command::ReadState(ReadStateCommand::SetNotificationPrefs(_))
            )
        })
        .into_iter()
        .map(|asked| match server.command(asked) {
            Some(Command::ReadState(ReadStateCommand::SetNotificationPrefs(p))) => (asked, p),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[gpui::test]
fn the_bell_is_drawn_again_when_a_timed_mute_ends(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    assert!(!bell_off(&view, cx));
    mute(&server, &session, cx);
    assert!(bell_off(&view, cx), "muted");
    clock_at(ENDS - 60_000, cx);
    wait(Duration::from_secs(29 * 60), cx);
    assert!(bell_off(&view, cx), "still, a minute before");
    clock_at(ENDS, cx);
    wait(Duration::from_secs(60), cx);
    assert!(!bell_off(&view, cx), "on the minute it ends");
}

#[gpui::test]
fn a_mute_that_ended_while_the_computer_slept_is_over_on_waking(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    mute(&server, &session, cx);
    assert!(bell_off(&view, cx));
    // Asleep: the wall clock went on, the timer didn't. The connection says something new.
    clock_at(ENDS + 60 * 60_000, cx);
    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    assert!(!bell_off(&view, cx));
}

/// Choosing "All new messages" while the timed mute is on.
fn chose_all(server: &TestServer, cx: &mut VisualTestContext) {
    let all = NotificationPrefs {
        mutes: vec![NotificationPref {
            scope: PrefScope::Channel(id("general")),
            muted: false,
            muted_until_ms: 0,
        }],
        levels: vec![LevelPref {
            scope: PrefScope::Channel(id("general")),
            level: Level::All,
        }],
        ..NotificationPrefs::default()
    };
    let sent = changes(server);
    assert_eq!(
        sent.len(),
        1,
        "one change:\n{}",
        snapshot(cx).root.outline()
    );
    assert_eq!(sent[0].1, all, "the level, and the mute ended with it");
}

#[gpui::test]
fn choosing_a_level_in_the_header_ends_the_timed_mute(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    mute(&server, &session, cx);
    go_to("tab", |l| l == words::NOTIFICATIONS, cx);
    activate(cx, "enter");
    go_to("down", |l| l.starts_with("All new messages"), cx);
    activate(cx, "enter");
    chose_all(&server, cx);
}

#[gpui::test]
fn choosing_a_level_in_the_sidebar_ends_the_timed_mute(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    mute(&server, &session, cx);
    go_to("tab", |l| l.starts_with("general"), cx);
    activate(cx, "shift-f10");
    go_to("down", |l| l == "Notifications", cx);
    activate(cx, "right");
    go_to("down", |l| l.starts_with("All new messages"), cx);
    activate(cx, "enter");
    chose_all(&server, cx);
}

/// The schedule's dialog, opened from the Inbox's settings.
fn schedule(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    open_inbox(&view, cx);
    answer_inbox(&server, &session, cx);
    go_to("tab", |l| l == words::NOTIFICATION_SETTINGS, cx);
    activate(cx, "enter");
    go_to("tab", |l| l == words::DND_SCHEDULE, cx);
    activate(cx, "enter");
    let tree = snapshot(cx);
    assert!(find(&tree, "Dialog", |l| l == words::SCHEDULE_TITLE).is_some());
    (view, server, session, cx)
}

/// The dialog says `sentence`, as an alert.
fn alerts(sentence: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), "Alert", |l| l.contains(sentence)).is_some()
}

fn schedule_open(cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), "Dialog", |l| l == words::SCHEDULE_TITLE).is_some()
}

#[gpui::test]
fn each_day_has_a_toggle_and_save_sends_the_days_chosen(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = schedule(cx);
    // Off: the days and times wait, and Tab passes them.
    let day = |name: &str, cx: &mut VisualTestContext| {
        let tree = snapshot(cx);
        let node = find(&tree, "Button", |l| l == name);
        node.unwrap_or_else(|| panic!("{name}:\n{}", tree.root.outline()))
            .clone()
    };
    for name in [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ] {
        let chip = day(name, cx);
        assert!(!chip.focusable && !chip.clickable, "{chip:?}");
    }
    // On: Tab goes to the times, then the days as one stop with arrows inside.
    activate(cx, "space");
    go_to("tab", |l| l == "Monday", cx);
    cx.simulate_keystrokes("right right right right right");
    cx.run_until_parked();
    let tree = snapshot(cx);
    let label = focused(&tree).and_then(|n| n.label.clone());
    assert_eq!(label.as_deref(), Some("Saturday"));
    activate(cx, "space");
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    go_to("tab", |l| l == words::SAVE, cx);
    activate(cx, "enter");
    let sent = changes(&server);
    let [(asked, prefs)] = &sent[..] else {
        panic!("one save: {sent:?}")
    };
    let saved = prefs.schedule.as_ref().expect("the schedule");
    assert!(saved.enabled);
    assert_eq!(saved.days, 0b11_1111, "Monday to Saturday");
    assert_eq!(saved.timezone, "UTC");
    assert!(schedule_open(cx), "until the server has it");
    server.say(Event::Reply(
        *asked,
        Ok(Reply::ReadState(ReadStateReply::NotificationPrefsSet(
            prefs.clone(),
        ))),
    ));
    poke(&session, cx);
    assert!(!schedule_open(cx), "saved: closed");
}

#[gpui::test]
fn a_save_refused_says_why_and_keeps_the_form(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = schedule(cx);
    activate(cx, "space");
    go_to("tab", |l| l == words::SAVE, cx);
    activate(cx, "enter");
    let (asked, _) = changes(&server)[0].clone();
    let error = ApiError::new(ErrorCode::NotFound, "Something went wrong.");
    server.say(Event::Reply(asked, Err(BackendError::Api(error))));
    poke(&session, cx);
    assert!(schedule_open(cx));
    assert!(alerts(
        "The schedule isn't saved. Something went wrong.",
        cx
    ));
    let tree = snapshot(cx);
    let on = find(&tree, "Switch", |l| l == words::SCHEDULE_SWITCH).expect("the switch");
    assert_eq!(on.states, ["toggled true"], "still on");
    // Again, and it goes: one more request.
    activate(cx, "enter");
    assert_eq!(changes(&server).len(), 2);
    assert!(!alerts("The schedule isn't saved.", cx), "said no longer");
}

#[gpui::test]
fn a_save_with_no_connection_says_so_and_sends_nothing(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = schedule(cx);
    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    activate(cx, "space");
    go_to("tab", |l| l == words::SAVE, cx);
    activate(cx, "enter");
    assert!(changes(&server).is_empty(), "nor waits to be sent later");
    assert!(schedule_open(cx));
    assert!(alerts(words::SAVE_OFFLINE, cx));
}
