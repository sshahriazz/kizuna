//! Settings → Keybindings' recorder, live (S17), headless: while it records, every key comes
//! to it before the window's bindings. Esc stops it (Settings stays open); keys another
//! shortcut uses, or a plain character, are refused with the reason and run nothing; Tab
//! leaves it. A second key makes a sequence (G129); Enter, or a pause, keeps the first alone;
//! the new keys are heard. ⌘+ and ⌘− go to the person's preferences, and a later change of
//! another preference keeps the size; ⌘0 puts it back to the default on every device (G130),
//! and the default chosen on another device shows here.

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{LayoutState, SessionStart};
use kizuna_client_view::settings::words;
use kizuna_feature_settings::appearance::{self, Change};
use kizuna_feature_settings::{OPEN_SETTINGS, Page};
use kizuna_session::{Command, IdentityCommand, IdentityReply, Preferences, Reply};
use kizuna_session::{Event, Push, ServerInfo};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::shortcuts::{self, actions::SHOW_SHORTCUTS};
use kizuna_ui_kit::tokens::Identity;
use settings_support::{answer, labelled, me, open, open_at, press, screen, tab_to};
use support::world::{shell, shell_window};
use support::{TestServer, find, poke, snapshot, wait};

fn updates(server: &TestServer) -> usize {
    server
        .all_sent(|c| matches!(c, Command::Identity(IdentityCommand::UpdatePreferences(_))))
        .len()
}

fn keys(id: &str, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| {
        cx.try_global::<shortcuts::ShortcutRegistry>()
            .and_then(|r| r.keys(id).map(str::to_owned))
    })
}

fn recording(cx: &mut VisualTestContext) -> bool {
    labelled(&snapshot(cx), |l| l == words::PRESS_KEYS)
}

/// The recorder shows the first key and waits for a second.
fn awaiting(cx: &mut VisualTestContext) -> bool {
    labelled(&snapshot(cx), |l| l.contains("Press a second key"))
}

/// Settings → Keybindings, recording Settings' own keys.
fn record_settings_keys(
    view: &gpui::Entity<kizuna_desktop::app_view::AppView>,
    cx: &mut VisualTestContext,
) {
    open_at(view, Page::Keybindings, cx);
    record("settings", "Change Settings", cx);
}

/// On Keybindings: the shortcuts found by `filter`, then `change` pressed.
fn record(filter: &str, change: &str, cx: &mut VisualTestContext) {
    tab_to("TextInput", words::FIND_SHORTCUT, cx);
    cx.simulate_keystrokes("secondary-a backspace");
    cx.simulate_input(filter);
    cx.run_until_parked();
    press(change, cx);
    assert!(recording(cx));
}

#[gpui::test]
fn esc_stops_recording_and_settings_stays_open(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    record_settings_keys(&view, cx);
    let before = keys(OPEN_SETTINGS, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!recording(cx));
    assert!(
        screen(&shell(&view, cx), cx).is_some(),
        "Esc stopped only the recorder"
    );
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Change Settings").is_some_and(|n| n.focused),
        "focus is back on Change:\n{}",
        tree.root.outline()
    );
    assert_eq!(keys(OPEN_SETTINGS, cx), before);
    assert_eq!(updates(&server), 0);
}

#[gpui::test]
fn keys_in_use_are_refused_and_run_nothing(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    record_settings_keys(&view, cx);
    let sheet = keys(SHOW_SHORTCUTS, cx).unwrap();
    cx.simulate_keystrokes(&sheet);
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.contains("is already used by")),
        "{}",
        tree.root.outline()
    );
    assert!(recording(cx), "it waits for other keys");
    assert!(
        !labelled(&tree, |l| l == "Keyboard shortcuts"),
        "the sheet didn't open:\n{}",
        tree.root.outline()
    );
    // A plain character would be typed: refused too.
    cx.simulate_keystrokes("y");
    cx.run_until_parked();
    assert!(labelled(&snapshot(cx), |l| l
        .contains("would get in the way of typing")));
    assert!(recording(cx));
    assert_eq!(updates(&server), 0);
}

#[gpui::test]
fn tab_leaves_the_recorder(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    record_settings_keys(&view, cx);
    let before = keys(OPEN_SETTINGS, cx);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(!recording(cx));
    assert!(screen(&shell(&view, cx), cx).is_some());
    assert_eq!(keys(OPEN_SETTINGS, cx), before);
    assert_eq!(updates(&server), 0);
}

/// The server's welcome: the account's preferences are asked for.
fn welcome(
    server: &TestServer,
    session: &gpui::Entity<kizuna_session::Session>,
    cx: &mut VisualTestContext,
) {
    server.say(Event::Welcome(ServerInfo {
        server_version: "test".into(),
        protocol: 1,
        min_client_version: "0.0.0".into(),
        heartbeat_interval: std::time::Duration::from_secs(30),
        session_id: "test-session".into(),
        principal_id: Some(me()),
        start: SessionStart::New,
        presence_kept: false,
    }));
    poke(session, cx);
}

#[gpui::test]
fn bigger_text_is_kept_when_another_preference_changes(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    welcome(&server, &session, cx);
    open(&view, cx);
    let mut loaded = Preferences::default();
    loaded.0.text_size_percent = Some(100);
    let fetch = |c: &Command| matches!(c, Command::Identity(IdentityCommand::FetchPreferences));
    answer(
        &server,
        &session,
        fetch,
        Reply::Identity(IdentityReply::Preferences(loaded)),
        cx,
    );

    cx.simulate_keystrokes("secondary-=");
    cx.run_until_parked();
    let scale = |cx: &mut VisualTestContext| cx.update(|_, cx| a11y::prefs(cx).text_scale());
    assert!((scale(cx) - 1.1).abs() < 0.001);
    let sent = server
        .sent(|c| matches!(c, Command::Identity(IdentityCommand::UpdatePreferences(_))))
        .and_then(|id| server.command(id));
    let Some(Command::Identity(IdentityCommand::UpdatePreferences(patch))) = sent else {
        panic!("⌘+ went to the account: {sent:?}");
    };
    assert_eq!(patch.set.0.text_size_percent, Some(110));

    cx.update(|_, cx| appearance::change(Change::Identity(Identity::Washi), cx));
    cx.run_until_parked();
    assert!((scale(cx) - 1.1).abs() < 0.001, "{}", scale(cx));
}

/// The keys last sent for Settings.
fn settings_keys_sent(server: &TestServer) -> Option<String> {
    let sent = server
        .sent(|c| matches!(c, Command::Identity(IdentityCommand::UpdatePreferences(_))))
        .and_then(|id| server.command(id));
    let Some(Command::Identity(IdentityCommand::UpdatePreferences(patch))) = sent else {
        return None;
    };
    patch.set.0.keybindings.get(OPEN_SETTINGS).cloned()
}

#[gpui::test]
fn a_second_key_makes_a_sequence_and_it_is_heard(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    record_settings_keys(&view, cx);
    cx.simulate_keystrokes("secondary-shift-y");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.contains("Press a second key")),
        "the first key is shown, waiting:\n{}",
        tree.root.outline()
    );
    assert_eq!(updates(&server), 0, "nothing bound yet");

    cx.simulate_keystrokes("secondary-shift-u");
    cx.run_until_parked();
    assert!(!recording(cx));
    let both = "secondary-shift-y secondary-shift-u";
    assert_eq!(keys(OPEN_SETTINGS, cx).as_deref(), Some(both));
    assert_eq!(settings_keys_sent(&server).as_deref(), Some(both));
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Status", |l| l.starts_with("Settings is now")).is_some(),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn a_pause_keeps_the_first_key_alone(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    record_settings_keys(&view, cx);
    cx.simulate_keystrokes("secondary-shift-y");
    cx.run_until_parked();
    assert_eq!(updates(&server), 0);
    wait(std::time::Duration::from_secs(2), cx);
    assert!(!recording(cx));
    assert_eq!(
        keys(OPEN_SETTINGS, cx).as_deref(),
        Some("secondary-shift-y")
    );
    assert_eq!(
        settings_keys_sent(&server).as_deref(),
        Some("secondary-shift-y")
    );
}

#[gpui::test]
fn text_size_back_to_the_default_follows_every_device(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    welcome(&server, &session, cx);
    open(&view, cx);
    let synced = |version: i64, percent: Option<u32>| {
        let mut p = Preferences::default();
        p.0.version = version;
        p.0.text_size_percent = percent;
        p
    };
    let fetch = |c: &Command| matches!(c, Command::Identity(IdentityCommand::FetchPreferences));
    let reply = Reply::Identity(IdentityReply::Synced {
        preferences: synced(1, Some(120)),
        layout: LayoutState::default(),
    });
    answer(&server, &session, fetch, reply, cx);
    let scale = |cx: &mut VisualTestContext| cx.update(|_, cx| a11y::prefs(cx).text_scale());
    assert!((scale(cx) - 1.2).abs() < 0.001, "{}", scale(cx));

    // ⌘0: the default here, and on the account.
    cx.simulate_keystrokes("secondary-0");
    cx.run_until_parked();
    assert!((scale(cx) - 1.0).abs() < 0.001, "{}", scale(cx));
    let sent = server
        .sent(|c| matches!(c, Command::Identity(IdentityCommand::UpdatePreferences(_))))
        .and_then(|id| server.command(id));
    let Some(Command::Identity(IdentityCommand::UpdatePreferences(patch))) = sent else {
        panic!("⌘0 went to the account: {sent:?}");
    };
    assert!(patch.reset_text_size);
    assert_eq!(patch.set.0.text_size_percent, None);
    let kept = Reply::Identity(IdentityReply::Preferences(synced(2, None)));
    let update =
        |c: &Command| matches!(c, Command::Identity(IdentityCommand::UpdatePreferences(_)));
    answer(&server, &session, update, kept, cx);
    assert!((scale(cx) - 1.0).abs() < 0.001, "{}", scale(cx));

    // Bigger on another device, then the default chosen there: each shows here.
    server.say(Event::Pushed(Push::PreferencesUpdated(synced(
        3,
        Some(120),
    ))));
    poke(&session, cx);
    assert!((scale(cx) - 1.2).abs() < 0.001, "{}", scale(cx));
    server.say(Event::Pushed(Push::PreferencesUpdated(synced(4, None))));
    poke(&session, cx);
    assert!((scale(cx) - 1.0).abs() < 0.001, "{}", scale(cx));
}

#[gpui::test]
fn enter_keeps_the_first_key_alone(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    record_settings_keys(&view, cx);
    cx.simulate_keystrokes("secondary-shift-y");
    cx.run_until_parked();
    assert!(awaiting(cx), "waiting for a second key");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!recording(cx) && !awaiting(cx));
    assert_eq!(
        keys(OPEN_SETTINGS, cx).as_deref(),
        Some("secondary-shift-y")
    );
    assert_eq!(
        settings_keys_sent(&server).as_deref(),
        Some("secondary-shift-y")
    );
}

#[gpui::test]
fn esc_while_the_second_key_is_awaited_changes_nothing(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    record_settings_keys(&view, cx);
    let before = keys(OPEN_SETTINGS, cx);
    cx.simulate_keystrokes("secondary-shift-y");
    cx.run_until_parked();
    assert!(awaiting(cx), "waiting for a second key");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!recording(cx) && !awaiting(cx));
    // The pause passing later binds nothing either.
    wait(std::time::Duration::from_secs(2), cx);
    assert_eq!(keys(OPEN_SETTINGS, cx), before);
    assert_eq!(updates(&server), 0);
}

#[gpui::test]
fn keys_another_sequence_starts_with_are_refused(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    record_settings_keys(&view, cx);
    cx.simulate_keystrokes("secondary-shift-y secondary-shift-u");
    cx.run_until_parked();
    assert_eq!(
        keys(OPEN_SETTINGS, cx).as_deref(),
        Some("secondary-shift-y secondary-shift-u")
    );
    let sent = updates(&server);

    // Another shortcut can't take ⌘⇧Y alone: Settings' sequence starts with it.
    record("sidebar", "Change Show or hide the sidebar", cx);
    cx.simulate_keystrokes("secondary-shift-y enter");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.contains("is already used by")),
        "{}",
        tree.root.outline()
    );
    assert!(recording(cx), "it waits for other keys");
    assert_eq!(updates(&server), sent);
}
