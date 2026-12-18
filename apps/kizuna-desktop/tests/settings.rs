//! Settings, live (S17), headless: ⌘, (or the presence picker's Settings) opens Settings in
//! place of the sidebar and the main pane, focus in its navigation, matching its snapshot; Esc
//! closes it and focus goes back. Appearance's identity cards change the look at once and send
//! it to the account; Accessibility's switches say what the system decides and send what the
//! account keeps; a shortcut changes by pressing its new keys; a connection update redraws
//! the status bar alone while Settings is open.

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::TestAppContext;
use kizuna_client_core::backend::preferences::Identity as WireIdentity;
use kizuna_client_view::settings::words;
use kizuna_feature_people::PeopleEvent;
use kizuna_feature_settings::Page;
use kizuna_feature_settings::names::{NAV_VIEW, SCREEN_VIEW};
use kizuna_session::{Command, Event, IdentityCommand, PreferencesPatch, RenderCounts};
use kizuna_ui_kit::tokens::Identity;
use kizuna_ui_kit::{a11y, theme};
use settings_support::{focused, labelled, open, open_at, page_outline, press, screen, tab_to};
use support::world::{connected, region, shell, shell_window};
use support::{activate, baseline, find, poke, snapshot};

/// The last preferences change sent.
fn patch_sent(server: &support::TestServer) -> PreferencesPatch {
    let id = server
        .sent(|c| matches!(c, Command::Identity(IdentityCommand::UpdatePreferences(_))))
        .expect("a change went to the account");
    match server.command(id) {
        Some(Command::Identity(IdentityCommand::UpdatePreferences(patch))) => patch,
        other => panic!("not a change: {other:?}"),
    }
}

#[gpui::test]
fn the_shortcut_opens_settings_and_esc_closes_it(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    let shell = shell(&view, cx);
    let before = focused(cx);
    open(&view, cx);
    assert_eq!(region(&shell, cx), Some("sidebar"));
    assert_eq!(focused(cx).as_deref(), Some("option:Profile"));

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    let nav = find(&tree, "Navigation", |l| l == words::SETTINGS).expect("the settings' nav");
    assert!(
        find(&tree, "Main", |l| l == words::PROFILE).is_some(),
        "the open page is the main landmark:\n{outline}"
    );
    assert!(
        find(&tree, "Navigation", |l| l == "Channels").is_none(),
        "the sidebar gives way:\n{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("settings-nav", &nav.outline());

    // Down moves through the pages; Enter shows one.
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("option:Sessions and devices"));
    activate(cx, "enter");
    let screen_now = screen(&shell, cx).expect("still open");
    assert_eq!(screen_now.read_with(cx, |s, _| s.page()), Page::Sessions);

    // Esc: Settings closes, focus goes back.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(screen(&shell, cx).is_none());
    assert_eq!(focused(cx), before);
}

#[gpui::test]
fn the_presence_pickers_settings_opens_settings(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    let people = cx.update(|_, cx| shell.read(cx).people().clone());
    cx.update(|_, cx| people.update(cx, |_, cx| cx.emit(PeopleEvent::Settings)));
    cx.run_until_parked();
    assert!(screen(&shell, cx).is_some());
    assert_eq!(region(&shell, cx), Some("sidebar"));
}

#[gpui::test]
fn an_identity_card_changes_the_look_and_sends_it_to_the_account(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Appearance, cx);
    let outline = page_outline(words::APPEARANCE, cx);
    baseline::check("settings-appearance", &outline);

    let tree = snapshot(cx);
    let washi = find(&tree, "RadioButton", |l| l.starts_with("Washi"))
        .unwrap_or_else(|| panic!("Washi's card:\n{}", tree.root.outline()))
        .label
        .clone()
        .unwrap();
    // The cards are one Tab stop: → moves to Washi, Space picks it.
    let matsuri = find(&tree, "RadioButton", |l| l.starts_with("Matsuri"))
        .and_then(|n| n.label.clone())
        .expect("Matsuri's card");
    tab_to("RadioButton", &matsuri, cx);
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert!(find(&snapshot(cx), "RadioButton", |l| l == washi).is_some_and(|n| n.focused));
    activate(cx, "space");
    let shown = cx.update(|_, cx| theme::preferences(cx).identity);
    assert_eq!(shown, Some(Identity::Washi));
    let patch = patch_sent(&server);
    assert_eq!(patch.set.0.identity, Some(i32::from(WireIdentity::Washi)));
}

#[gpui::test]
fn accessibility_sends_what_the_account_keeps(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Accessibility, cx);
    let outline = page_outline(words::ACCESSIBILITY, cx);
    // Coming soon: shown, and no Tab stop.
    let tree = snapshot(cx);
    for coming in [
        words::ANIMATE_EMOJI,
        words::FOCUS_RINGS,
        words::UNDERLINE_LINKS,
    ] {
        let switch = find(&tree, "Switch", |l| l == coming).expect("shown");
        assert!(!switch.focusable, "{coming:?}:\n{outline}");
    }
    baseline::check("settings-accessibility", &outline);

    tab_to("Switch", words::ANNOUNCE, cx);
    activate(cx, "space");
    let patch = patch_sent(&server);
    assert_eq!(patch.set.0.announce_new_messages, Some(false));

    // The system asks for reduced motion while the page is open: on, and locked.
    let os = a11y::OsPrefs {
        reduce_motion: true,
        ..a11y::OsPrefs::default()
    };
    cx.update(|_, cx| a11y::set_os_prefs(os, cx));
    cx.run_until_parked();
    let tree = snapshot(cx);
    let reduce = find(&tree, "Switch", |l| l == words::REDUCE_MOTION).expect("shown");
    assert!(
        reduce.states.iter().any(|s| s == "toggled true") && !reduce.focusable,
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn a_shortcut_changes_by_pressing_its_new_keys(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Keybindings, cx);
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l == words::FIND_SHORTCUT),
        "{}",
        tree.root.outline()
    );

    // The filter narrows the list.
    tab_to("TextInput", words::FIND_SHORTCUT, cx);
    cx.simulate_input("settings");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Change Settings").is_some(),
        "{}",
        tree.root.outline()
    );
    assert!(
        find(&tree, "Button", |l| l == "Change Show or hide the sidebar").is_none(),
        "{}",
        tree.root.outline()
    );

    // Change, then the new keys: they're used at once and go to the account.
    press("Change Settings", cx);
    assert!(labelled(&snapshot(cx), |l| l == words::PRESS_KEYS));
    cx.simulate_keystrokes("secondary-shift-y");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        !labelled(&tree, |l| l == words::PRESS_KEYS),
        "{}",
        tree.root.outline()
    );
    let patch = patch_sent(&server);
    let keys = patch
        .set
        .0
        .keybindings
        .get(kizuna_feature_settings::OPEN_SETTINGS);
    // Written so every OS reads it: ⌘ on macOS, Ctrl elsewhere.
    assert_eq!(keys.map(String::as_str), Some("secondary-shift-y"));
}

#[gpui::test]
fn a_connection_update_redraws_the_status_bar_alone_while_settings_is_open(
    cx: &mut TestAppContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    open_at(&view, Page::Appearance, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = counts.snapshot();
    assert!(drawn.contains_key(SCREEN_VIEW), "{drawn:?}");
    assert!(drawn.contains_key(NAV_VIEW), "{drawn:?}");

    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn: Vec<&str> = counts.since(&before).into_keys().collect();
    assert_eq!(redrawn, ["status-bar"]);
}
