//! The right panel's motion, headless, with real motion tokens (docs/04 §7.3 rows 1, 2 and 16;
//! the gap audit's G16–G20, G143, G163):
//!
//! - **Opening and closing draw the panel's content once**, not each frame; the message rows
//!   lay out once, and the header, composer and rail don't draw while it moves; the main pane
//!   lays out once each way.
//! - **Closing keeps what it shows** (the member list stays the member list, not "Details")
//!   until the pane has gone; then ⌘. opens what it showed last (owner decision 16), or the
//!   details when nothing else was open. The landmark is named after what it shows
//!   ("Members").
//! - **⌘. pressed again while it closes** brings back what it showed.
//! - **Reduce motion**: the same, with the reduced fade and no slide.
//! - **Changed place while it closes**: ⌘. pressed again shows the new workspace's members,
//!   not the old one's.
//!
//! (Another device opening it: `right_panel_remote.rs`.)

#![allow(clippy::unwrap_used)]

mod people_world;
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Shell;
use kizuna_desktop::shell::names::{
    BANNER_VIEW, COMPOSER_VIEW, DETAILS_VIEW, HEADER_VIEW, MAIN, MAIN_VIEW, RAIL_VIEW,
};
use kizuna_feature_messaging::names::{ROW_VIEW, SCREEN_VIEW};
use kizuna_feature_people::ToggleMembers;
use kizuna_feature_people::names::MEMBERS_VIEW;
use kizuna_session::{Event, Push, RenderCounts, Session};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::shell::ToggleRightPanel;
use people_world::{answer_members, member};
use support::motion::{frame, on_screen, open, quiet};
use support::poke;
use support::world::{id, region, shell, workspace};
use support::{TestServer, snapshot};

/// #general open with real motion, counting renders.
fn opened(
    cx: &mut TestAppContext,
) -> (
    Entity<Shell>,
    TestServer,
    Entity<Session>,
    RenderCounts,
    &mut VisualTestContext,
) {
    let (view, server, session, cx): (Entity<AppView>, _, _, _) = open(8, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    let shell = shell(&view, cx);
    (shell, server, session, counts, cx)
}

/// The member list in the right panel, answered, once nothing moves.
fn members(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    cx.dispatch_action(ToggleMembers);
    cx.run_until_parked();
    let list = vec![member("ada", "Ada"), member("mateo", "Mateo")];
    answer_members(false, list, server, session, cx);
    quiet(cx);
}

fn main_width(cx: &mut VisualTestContext) -> gpui::Pixels {
    cx.debug_bounds(MAIN).expect("the main pane").size.width
}

fn label(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> &'static str {
    shell.read_with(cx, |s, cx| s.right_label(cx))
}

/// Frames until nothing asks for one, checking `each` after every frame; how many ran.
fn moving(cx: &mut VisualTestContext, mut each: impl FnMut(&mut VisualTestContext)) -> u64 {
    let mut frames = 0;
    for _ in 0..120 {
        let ran = frame(cx, 16);
        each(cx);
        frames += 1;
        if ran == 0 && frame(cx, 16) == 0 {
            return frames;
        }
    }
    panic!("the panel never settled");
}

#[gpui::test]
fn opening_and_closing_draw_the_content_once_and_no_message_row(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = open(8, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    let shell = shell(&view, cx);
    let rows = on_screen(&view, cx).len() as u64;
    let wide = main_width(cx);

    // Opening (⌘.): the main pane narrows at once…
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    let narrow = main_width(cx);
    assert!(narrow < wide, "it narrows at once");
    let before = counts.snapshot();
    let frames = moving(cx, |cx| assert_eq!(main_width(cx), narrow, "one re-wrap"));
    assert!(frames > 5, "it moves: {frames} frames");
    let drawn = counts.since(&before);
    // …and while the surface widens, its content was drawn as it first showed, the rows on
    // screen at most once (laid out at the new width, not each frame), and nothing else draws:
    // not the header, the composer or the rail.
    assert!(
        drawn.get(DETAILS_VIEW).is_none_or(|n| *n <= 1),
        "the panel's content draws once, not each frame: {drawn:?}"
    );
    let row_draws = drawn.get(ROW_VIEW).copied().unwrap_or(0);
    assert!(
        row_draws <= rows + 2,
        "rows lay out once: {drawn:?} over {frames} frames"
    );
    // The thin views over the list arrange again with the shell, at most once a frame.
    for thin in [BANNER_VIEW, MAIN_VIEW, SCREEN_VIEW] {
        let n = drawn.get(thin).copied().unwrap_or(0);
        assert!(
            n <= frames + 1,
            "{thin} at most once a frame: {drawn:?} over {frames}"
        );
    }
    for quiet_view in [HEADER_VIEW, COMPOSER_VIEW, RAIL_VIEW] {
        assert!(!drawn.contains_key(quiet_view), "{quiet_view}: {drawn:?}");
    }

    // Closing: the slot stays while it narrows, then the main pane widens once.
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    let before = counts.snapshot();
    let mut widths = Vec::new();
    moving(cx, |cx| widths.push(main_width(cx)));
    assert_eq!(widths.last(), Some(&wide), "wide again");
    let steps = widths.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(steps <= 1, "the main pane widens in one step: {widths:?}");
    let drawn = counts.since(&before);
    assert!(
        !drawn.contains_key(DETAILS_VIEW),
        "its content isn't drawn again while it closes: {drawn:?}"
    );
    // Focus goes back to the composer as it starts to close, which draws it and the header
    // once; not each frame, and the rail not at all.
    for once in [HEADER_VIEW, COMPOSER_VIEW] {
        assert!(drawn.get(once).is_none_or(|n| *n <= 1), "{once}: {drawn:?}");
    }
    assert!(!drawn.contains_key(RAIL_VIEW), "{drawn:?}");
}

#[gpui::test]
fn a_closing_member_list_stays_until_the_panel_has_gone(cx: &mut TestAppContext) {
    let (shell, server, session, counts, cx) = opened(cx);
    members(&server, &session, cx);
    assert_eq!(label(&shell, cx), "Members", "named after what it shows");

    // Closing: it shows the member list all the way, never the details.
    cx.dispatch_action(ToggleMembers);
    cx.run_until_parked();
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    let before = counts.snapshot();
    let mut labels = Vec::new();
    let mut drawn = Vec::new();
    moving(cx, |cx| {
        labels.push(label(&shell, cx));
        drawn.push(
            cx.debug_bounds(kizuna_desktop::shell::names::DETAILS)
                .is_some(),
        );
    });
    let shown = labels.iter().zip(&drawn).filter(|(_, d)| **d);
    for (label, _) in shown {
        assert_eq!(*label, "Members", "while it closes: {labels:?}");
    }
    assert!(
        drawn.iter().filter(|d| **d).count() > 2,
        "it closed over frames"
    );
    let seen = counts.since(&before);
    assert!(
        !seen.contains_key(MEMBERS_VIEW),
        "the member list isn't drawn again as it closes: {seen:?}"
    );
    // Gone, the list goes too; ⌘. brings a member list back, as the v1 sample did (owner
    // decision 16), with focus in it.
    assert_eq!(label(&shell, cx), "Details");
    assert!(shell.read_with(cx, |s, _| s.members_panel().is_none()));
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    assert_eq!(label(&shell, cx), "Members", "what it showed last");
    assert!(shell.read_with(cx, |s, _| s.members_panel().is_some()));
    assert_eq!(region(&shell, cx), Some("details"), "focus in it");
    quiet(cx);
}

#[gpui::test]
fn after_a_full_close_it_opens_the_details_when_nothing_else_was_open(cx: &mut TestAppContext) {
    let (shell, _server, _session, _counts, cx) = opened(cx);
    for _ in 0..2 {
        cx.dispatch_action(ToggleRightPanel);
        cx.run_until_parked();
        assert_eq!(label(&shell, cx), "Details");
        quiet(cx);
        cx.dispatch_action(ToggleRightPanel);
        cx.run_until_parked();
        quiet(cx);
        assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    }
}

#[gpui::test]
fn pressed_again_while_it_closes_it_shows_what_it_showed(cx: &mut TestAppContext) {
    let (shell, server, session, _counts, cx) = opened(cx);
    members(&server, &session, cx);
    let list = shell.read_with(cx, |s, _| s.members_panel().cloned().unwrap());

    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    frame(cx, 16);
    frame(cx, 16);
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.sizes().right_open));
    let back = shell.read_with(cx, |s, _| s.members_panel().cloned());
    assert_eq!(
        back.map(|p| p.entity_id()),
        Some(list.entity_id()),
        "the same list"
    );
    assert_eq!(label(&shell, cx), "Members");
    assert_eq!(region(&shell, cx), Some("details"), "focus in it again");
    quiet(cx);
    assert!(shell.read_with(cx, |s, _| s.members_panel().is_some()));
    // Its landmark is named after what it shows (G143). (The tree is taken last: with it on,
    // the test window draws every view each frame.)
    let tree = snapshot(cx);
    assert!(
        support::find(&tree, "Complementary", |l| l == "Members").is_some(),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn under_reduce_motion_it_fades_in_place_and_still_keeps_its_content(cx: &mut TestAppContext) {
    let (shell, server, session, _counts, cx) = opened(cx);
    cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    members(&server, &session, cx);
    let open = cx
        .debug_bounds(kizuna_desktop::shell::names::DETAILS)
        .expect("open")
        .size
        .width;
    cx.dispatch_action(ToggleMembers);
    cx.run_until_parked();
    let mut widths = Vec::new();
    let frames = moving(cx, |cx| {
        let pane = cx.debug_bounds(kizuna_desktop::shell::names::DETAILS);
        widths.extend(pane.map(|b| b.size.width));
        if pane.is_some() {
            assert_eq!(label(&shell, cx), "Members");
        }
    });
    assert!(widths.iter().all(|w| *w == open), "no slide: {widths:?}");
    let reduced = cx.update(|_, cx| {
        kizuna_ui_kit::ActiveTheme::theme(cx)
            .motion
            .duration
            .reduced
            .exit
    });
    assert!(
        frames <= reduced.as_millis() as u64 / 16 + 4,
        "the reduced fade, then gone: {frames} frames"
    );
    assert_eq!(label(&shell, cx), "Details");
}

#[gpui::test]
fn reopened_after_the_place_changed_it_shows_the_new_place(cx: &mut TestAppContext) {
    let (shell, server, session, _counts, cx) = opened(cx);
    server.say(Event::Pushed(Push::WorkspaceCreated(workspace("beta"))));
    poke(&session, cx);
    members(&server, &session, cx);
    let listed = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            s.members_panel().map(|p| p.read(cx).workspace())
        })
    };
    assert_eq!(listed(cx), Some(id("acme")));

    // Closing, then another workspace, then ⌘. before the panel has gone.
    cx.dispatch_action(ToggleMembers);
    cx.run_until_parked();
    frame(cx, 16);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open_workspace(id("beta"), cx));
    cx.run_until_parked();
    // The place focus was in has gone with acme's channel: as a person would, focus the
    // sidebar (its account strip) before pressing ⌘.
    let strip = shell.read_with(cx, |s, cx| s.account_strip(cx));
    let button = strip.read_with(cx, |s, _| s.focus().clone());
    cx.update(|window, cx| window.focus(&button, cx));
    cx.run_until_parked();
    frame(cx, 16);
    assert!(
        shell.read_with(cx, |s, _| s.members_panel().is_none()),
        "still closing"
    );
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.sizes().right_open));
    assert_eq!(listed(cx), Some(id("beta")), "beta's members, not acme's");
    quiet(cx);
    assert_eq!(listed(cx), Some(id("beta")));
}
