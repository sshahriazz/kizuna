//! K19's components in a headless window (docs/04 §9.8, §10.3, §11.3): what a screen reader
//! hears from each status (its role, its name, a progress bar's value as a percentage, a
//! skeleton's group and none of its blocks); skeletons and spinners waiting for
//! `delay-pending`; "Try again", "Details" and "Reconnect now" pressing; the connection banner
//! growing in and going after its text, and under reduce motion at full height at once; a
//! progress fill following its value, and jumping under reduce motion; and the screen-state
//! frame drawing the state it is given. Live-region politeness and the busy mark are pinned
//! where they are set (`status::politeness`, `press::region`): GPUI's dump doesn't carry them.

mod status_support;

use gpui::{Pixels, TestAppContext, VisualTestContext};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::status::{
    CANT_CONNECT_MESSAGE, Connection, OFFLINE_MESSAGE, RECONNECTING, ScreenState,
};
use kizuna_ui_kit::theme;
use status_support::{aria, bounds, click, find, frame, open, redraw, settle, snapshot};

fn near(a: Pixels, b: Pixels) -> bool {
    (f32::from(a) - f32::from(b)).abs() < 1.0
}

#[gpui::test]
fn screen_readers_hear_each_status_by_its_role_and_name(cx: &mut TestAppContext) {
    let t = open(cx, |_| {});
    let tree = snapshot(t.cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let heard = |role: &str, label: &str| {
        find(&tree, role, label).unwrap_or_else(|| panic!("{role} \"{label}\" is in the tree"))
    };
    heard("Status", "Your trial ends in 3 days.");
    heard("Alert", "Couldn't sync this workspace.");
    heard("Note", "Messages here are kept for 30 days.");
    assert!(
        heard("Heading", "You're all caught up")
            .states
            .contains(&"level 1".to_owned()),
        "an empty state filling a pane heads it"
    );
    heard("Label", "New mentions and replies land here.");
    heard(
        "Alert",
        "Couldn't load messages. Check your connection and try again.",
    );
    heard("Alert", "Couldn't load this channel");
    assert!(
        heard("Button", "Details")
            .states
            .contains(&"collapsed".to_owned()),
        "the details row starts shut"
    );
    heard("Status", "You don't have access to #design");
    heard("ProgressIndicator", "Uploading design.fig");
    heard("Status", "Changes saved.");
    let retries = tree
        .root
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "Button" && n.label.as_deref() == Some("Try again"))
        .count();
    assert_eq!(retries, 2, "the inline and the screen error each offer one");
    let described = aria(t.cx, "Alert", "Couldn't load this channel");
    assert_eq!(
        described["description"], "Check your connection and try again.",
        "a screen error's sentence is its description"
    );
}

#[gpui::test]
fn a_progress_bar_is_heard_with_its_value_as_a_percentage(cx: &mut TestAppContext) {
    let t = open(cx, |_| {});
    let bar = aria(t.cx, "ProgressIndicator", "Uploading design.fig");
    assert_eq!(bar["numeric_value"].as_f64(), Some(45.0));
    assert_eq!(bar["min_numeric_value"].as_f64(), Some(0.0));
    assert_eq!(bar["max_numeric_value"].as_f64(), Some(100.0));
    assert_eq!(bar["value"], "45%");
    t.knobs.progress.set(0.8);
    let bar = aria(t.cx, "ProgressIndicator", "Uploading design.fig");
    assert_eq!(
        bar["numeric_value"].as_f64(),
        Some(80.0),
        "the new value at once, though the fill eases"
    );
}

#[gpui::test]
fn skeletons_and_spinners_wait_for_delay_pending(cx: &mut TestAppContext) {
    let t = open(cx, |_| {});
    let delay = t.cx.update(|_, cx| cx.theme().motion.delay.pending);
    assert!(!delay.is_zero(), "motion is not zeroed here");
    t.knobs.waiting.set(true);
    redraw(t.cx);
    let shown = |cx: &mut VisualTestContext| {
        let tree = snapshot(cx);
        (
            // How many nodes under the group say anything: its blocks are decorative.
            find(&tree, "Group", "Loading messages").map(|group| {
                group
                    .walk()
                    .into_iter()
                    .skip(1)
                    .filter(|(_, n)| n.label.is_some())
                    .count()
            }),
            find(&tree, "ProgressIndicator", "Searching…").is_some(),
        )
    };
    assert_eq!(shown(t.cx), (None, false), "nothing yet");
    t.cx.executor().advance_clock(delay / 2);
    t.cx.run_until_parked();
    assert_eq!(shown(t.cx), (None, false), "a fast load never flashes them");
    t.cx.executor().advance_clock(delay);
    t.cx.run_until_parked();
    assert_eq!(
        shown(t.cx),
        (Some(0), true),
        "after delay-pending: the named group, its blocks decorative, and the spinner"
    );
}

#[gpui::test]
fn with_motion_zeroed_they_show_at_once(cx: &mut TestAppContext) {
    let t = open(cx, |cx| theme::set_motion_zeroed(true, cx));
    t.knobs.waiting.set(true);
    let tree = snapshot(t.cx);
    assert!(find(&tree, "Group", "Loading messages").is_some());
    assert!(find(&tree, "ProgressIndicator", "Searching…").is_some());
}

#[gpui::test]
fn try_again_details_and_reconnect_each_press(cx: &mut TestAppContext) {
    let t = open(cx, |_| {});
    click(t.cx, "load-retry");
    click(t.cx, "screen-retry");
    assert_eq!(*t.clicks.borrow(), ["retry", "screen-retry"]);

    assert!(find(&snapshot(t.cx), "Label", "ERR-42").is_none(), "shut");
    click(t.cx, "screen-details-toggle");
    let tree = snapshot(t.cx);
    assert!(
        find(&tree, "Button", "Details").is_some_and(|n| n.states.contains(&"expanded".to_owned())),
        "heard open"
    );
    assert!(find(&tree, "Label", "ERR-42").is_some(), "the error's ID");

    t.knobs.connection.set(Connection::Offline);
    redraw(t.cx);
    settle(t.cx);
    find(&snapshot(t.cx), "Status", OFFLINE_MESSAGE).expect("offline, read out politely");
    click(t.cx, "connection-reconnect");
    assert_eq!(t.clicks.borrow().last(), Some(&"reconnect"));

    // In danger colours, still news and not an interruption: a status, never an alert.
    t.knobs.connection.set(Connection::CantConnect);
    redraw(t.cx);
    settle(t.cx);
    let tree = snapshot(t.cx);
    find(&tree, "Status", CANT_CONNECT_MESSAGE).expect("can't connect, read out politely");
    assert!(
        find(&tree, "Alert", CANT_CONNECT_MESSAGE).is_none(),
        "not an alert"
    );
}

#[gpui::test]
fn the_connection_banner_grows_in_and_goes_after_its_text(cx: &mut TestAppContext) {
    let t = open(cx, |_| {});
    let full = t.cx.update(|_, cx| {
        let theme = cx.theme();
        theme.size.control + theme.line.divider
    });
    let height = |cx: &mut VisualTestContext| {
        cx.debug_bounds("connection")
            .map_or(Pixels::ZERO, |b| b.size.height)
    };
    assert!(near(height(t.cx), Pixels::ZERO), "online: nothing");
    t.knobs.connection.set(Connection::Offline);
    redraw(t.cx);
    frame(t.cx, 16);
    frame(t.cx, 16);
    let growing = height(t.cx);
    assert!(
        growing > Pixels::ZERO && growing < full,
        "on its way: {growing:?} of {full:?}"
    );
    settle(t.cx);
    assert!(near(height(t.cx), full), "full height");

    t.knobs.connection.set(Connection::Online);
    redraw(t.cx);
    frame(t.cx, 16);
    assert!(
        near(height(t.cx), full),
        "its text fades first; the bar keeps its height"
    );
    settle(t.cx);
    assert!(near(height(t.cx), Pixels::ZERO), "gone");
}

#[gpui::test]
fn under_reduce_motion_the_banner_is_full_height_at_once_and_goes_at_once(cx: &mut TestAppContext) {
    let t = open(cx, |cx| a11y::set_reduce_motion(true, cx));
    let full = t.cx.update(|_, cx| {
        let theme = cx.theme();
        theme.size.control + theme.line.divider
    });
    t.knobs.connection.set(Connection::Reconnecting);
    redraw(t.cx);
    frame(t.cx, 0);
    assert!(near(bounds(t.cx, "connection").size.height, full));
    find(&snapshot(t.cx), "Status", RECONNECTING).expect("reconnecting");
    t.knobs.connection.set(Connection::Online);
    redraw(t.cx);
    frame(t.cx, 0);
    let gone =
        t.cx.debug_bounds("connection")
            .map_or(Pixels::ZERO, |b| b.size.height);
    assert!(near(gone, Pixels::ZERO), "going is instant: {gone:?}");
}

#[gpui::test]
fn a_progress_fill_follows_its_value_and_jumps_under_reduce_motion(cx: &mut TestAppContext) {
    let t = open(cx, |_| {});
    let share = |cx: &mut VisualTestContext| {
        f32::from(bounds(cx, "upload-fill").size.width) / f32::from(bounds(cx, "upload").size.width)
    };
    assert!(
        (share(t.cx) - 0.45).abs() < 0.01,
        "drawn at its value at first"
    );
    t.knobs.progress.set(0.9);
    redraw(t.cx);
    frame(t.cx, 16);
    let moving = share(t.cx);
    assert!(moving > 0.45 && moving < 0.9, "on its way: {moving}");
    settle(t.cx);
    assert!((share(t.cx) - 0.9).abs() < 0.01, "there");

    t.cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    t.knobs.progress.set(0.2);
    redraw(t.cx);
    frame(t.cx, 0);
    assert!(
        (share(t.cx) - 0.2).abs() < 0.01,
        "jumps under reduce motion"
    );
}

#[gpui::test]
fn the_frame_draws_the_state_it_is_given(cx: &mut TestAppContext) {
    let t = open(cx, |_| {});
    let expect = [
        (ScreenState::Loading, "Group", "Loading members"),
        (ScreenState::Empty, "Heading", "No members yet"),
        (ScreenState::Populated, "Label", "Member list"),
        (ScreenState::Error, "Alert", "Couldn't load members"),
        (ScreenState::Offline, "Status", OFFLINE_MESSAGE),
        (ScreenState::Reconnecting, "Status", RECONNECTING),
        (
            ScreenState::PermissionDenied,
            "Status",
            "You don't have access to #members",
        ),
    ];
    for (state, role, label) in expect {
        t.knobs.frame.set(state);
        redraw(t.cx);
        settle(t.cx);
        let tree = snapshot(t.cx);
        assert!(
            find(&tree, role, label).is_some(),
            "{state:?}: {role} \"{label}\""
        );
        let content = find(&tree, "Label", "Member list").is_some();
        assert_eq!(content, state.shows_content(), "{state:?}: its content");
    }
    assert!(!ScreenState::Offline.server_reachable());
    assert!(!ScreenState::Reconnecting.server_reachable());
    assert!(ScreenState::Populated.server_reachable());
}

#[gpui::test]
fn a_narrow_spinner_is_its_glyph_alone_and_its_words_are_its_name(cx: &mut TestAppContext) {
    let t = open(cx, |cx| theme::set_motion_zeroed(true, cx));
    t.knobs.waiting.set(true);
    let tree = snapshot(t.cx);
    let narrow = find(&tree, "ProgressIndicator", "Loading workspaces…").expect("named");
    assert!(
        narrow.children.iter().all(|n| n.label.is_none()),
        "no words shown: {narrow:?}"
    );
    // The glyph fits a narrow column (the rail): no wider than its holder.
    let (holder, glyph) = (
        t.cx.debug_bounds("narrow-holder").expect("drawn"),
        t.cx.debug_bounds("narrow").expect("drawn"),
    );
    assert!(
        glyph.size.width <= holder.size.width,
        "{glyph:?} in {holder:?}"
    );
}

#[gpui::test]
fn an_inline_error_wraps_where_it_doesnt_fit(cx: &mut TestAppContext) {
    let t = open(cx, |_| {});
    let one = bounds(t.cx, "error-line");
    t.cx.simulate_resize(gpui::size(gpui::px(240.0), one.bottom() * 3.0));
    redraw(t.cx);
    let line = bounds(t.cx, "error-line");
    assert!(line.right() <= gpui::px(240.0), "cut off: {line:?}");
    assert!(line.size.height > one.size.height * 1.5, "{line:?}");
}
