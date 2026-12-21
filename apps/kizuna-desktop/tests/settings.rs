//! Settings, live (S17), headless: ⌘, (or the presence picker's Settings) opens Settings in
//! place of the sidebar and the main pane, focus in its navigation, matching its snapshot; Esc
//! closes it and focus goes back. Appearance's identity cards change the look at once and send
//! it to the account; Accessibility's switches say what the system decides and send what the
//! account keeps; Always show focus rings and Underline links are Tab stops that apply at once
//! (a ring stays after the pointer moves, every link is underlined) and are kept by the account
//! (whose value, loaded, wins); a shortcut changes by pressing its new keys; a connection
//! update redraws the status bar alone while Settings is open.

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::TestAppContext;
use kizuna_client_core::backend::preferences::Identity as WireIdentity;
use kizuna_client_core::backend::{LayoutState, SessionStart};
use kizuna_client_view::settings::words;
use kizuna_feature_people::PeopleEvent;
use kizuna_feature_settings::Page;
use kizuna_feature_settings::names::{NAV_VIEW, SCREEN_VIEW};
use kizuna_session::{
    Command, Event, IdentityCommand, IdentityReply, Preferences, PreferencesPatch, Push,
    RenderCounts, Reply, ServerInfo,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::tokens::Identity;
use kizuna_ui_kit::{a11y, link, theme};
use settings_support::{
    answer, focused, labelled, me, open, open_at, page_outline, press, screen, tab_to,
};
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
    // Coming soon (the contract has no field yet): shown, and no Tab stop.
    let tree = snapshot(cx);
    let emoji = find(&tree, "Switch", |l| l == words::ANIMATE_EMOJI).expect("shown");
    assert!(!emoji.focusable, "{outline}");
    for live in [words::FOCUS_RINGS, words::UNDERLINE_LINKS] {
        let switch = find(&tree, "Switch", |l| l == live).expect("shown");
        assert!(
            switch.focusable && switch.states.iter().any(|s| s == "toggled false"),
            "{live:?}: a Tab stop, off by default:\n{outline}"
        );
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

/// The edge colour of the edged quad drawn exactly over `name`, if one is.
fn edge(cx: &mut gpui::VisualTestContext, name: &'static str) -> Option<gpui::Hsla> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let bounds = cx.debug_bounds(name)?;
    cx.update(|window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .find(|quad| {
                let b = &quad.bounds;
                quad.border_color.a > 0.0
                    && (b.origin.x.0 - f32::from(bounds.origin.x) * scale).abs() < 0.5
                    && (b.origin.y.0 - f32::from(bounds.origin.y) * scale).abs() < 0.5
                    && (b.size.width.0 - f32::from(bounds.size.width) * scale).abs() < 0.5
            })
            .map(|quad| quad.border_color)
    })
}

/// Whether the switch named `name` is heard on.
fn heard_on(name: &str, cx: &mut gpui::VisualTestContext) -> bool {
    let tree = snapshot(cx);
    find(&tree, "Switch", |l| l == name)
        .unwrap_or_else(|| panic!("{name:?}:\n{}", tree.root.outline()))
        .states
        .iter()
        .any(|s| s == "toggled true")
}

#[gpui::test]
fn focus_rings_and_underline_links_apply_at_once_and_the_account_keeps_them(
    cx: &mut TestAppContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Accessibility, cx);
    let ring = cx.update(|_, cx| cx.theme().colors.focus_ring);
    const TRACK: &str = "a11y-focus-rings-track";

    // Always show focus rings: Space turns it on, here at once, and it goes to the account.
    tab_to("Switch", words::FOCUS_RINGS, cx);
    activate(cx, "space");
    assert!(cx.update(|_, cx| a11y::prefs(cx).focus_rings));
    assert!(heard_on(words::FOCUS_RINGS, cx));
    assert_eq!(patch_sent(&server).set.0.focus_rings, Some(true));
    // The pointer moves (no longer the keyboard's focus): the switch keeps its ring.
    cx.simulate_mouse_move(
        gpui::point(gpui::px(5.0), gpui::px(1190.0)),
        None,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    assert!(cx.update(|window, _| !window.last_input_was_keyboard()));
    assert_eq!(edge(cx, TRACK), Some(ring), "ringed after the pointer too");

    // Underline links: the same, and links standing alone are underlined at rest now.
    tab_to("Switch", words::UNDERLINE_LINKS, cx);
    assert!(!cx.update(|_, cx| link::underlined_at_rest(true, cx)));
    activate(cx, "space");
    assert!(cx.update(|_, cx| a11y::prefs(cx).underline_links));
    assert!(cx.update(|_, cx| link::underlined_at_rest(true, cx)));
    assert!(heard_on(words::UNDERLINE_LINKS, cx));
    assert_eq!(patch_sent(&server).set.0.underline_links, Some(true));

    // Space again turns rings off: once the pointer moves, the focused switch shows none.
    tab_to("Switch", words::FOCUS_RINGS, cx);
    activate(cx, "space");
    assert_eq!(patch_sent(&server).set.0.focus_rings, Some(false));
    cx.simulate_mouse_move(
        gpui::point(gpui::px(6.0), gpui::px(1190.0)),
        None,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    assert_ne!(edge(cx, TRACK), Some(ring), "the keyboard's ring only");

    // The account confirms the changes (the last answer carries those before it); then
    // another device changes both: they apply here, and the switches follow.
    let mut kept = Preferences::default();
    kept.0.version = 3;
    kept.0.focus_rings = Some(false);
    kept.0.underline_links = Some(true);
    let update =
        |c: &Command| matches!(c, Command::Identity(IdentityCommand::UpdatePreferences(_)));
    answer(
        &server,
        &session,
        update,
        Reply::Identity(IdentityReply::Preferences(kept.clone())),
        cx,
    );
    // The account's preferences load (after a restart, or a reconnect): what it keeps shows.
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
    poke(&session, cx);
    let fetch = |c: &Command| matches!(c, Command::Identity(IdentityCommand::FetchPreferences));
    answer(
        &server,
        &session,
        fetch,
        Reply::Identity(IdentityReply::Synced {
            preferences: kept.clone(),
            layout: LayoutState::default(),
        }),
        cx,
    );
    let applied = cx.update(|_, cx| {
        let p = a11y::prefs(cx);
        (p.focus_rings, p.underline_links)
    });
    assert_eq!(applied, (false, true), "as the account keeps them");
    assert!(!heard_on(words::FOCUS_RINGS, cx) && heard_on(words::UNDERLINE_LINKS, cx));
    kept.0.version = 4;
    kept.0.focus_rings = Some(true);
    kept.0.underline_links = Some(false);
    server.say(Event::Pushed(Push::PreferencesUpdated(kept)));
    poke(&session, cx);
    let applied = cx.update(|_, cx| {
        let p = a11y::prefs(cx);
        (p.focus_rings, p.underline_links)
    });
    assert_eq!(applied, (true, false));
    assert!(heard_on(words::FOCUS_RINGS, cx));
    assert!(!heard_on(words::UNDERLINE_LINKS, cx));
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

    // Change, then the new keys (Enter: these alone, no second key): they're used at once
    // and go to the account.
    press("Change Settings", cx);
    assert!(labelled(&snapshot(cx), |l| l == words::PRESS_KEYS));
    cx.simulate_keystrokes("secondary-shift-y enter");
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
