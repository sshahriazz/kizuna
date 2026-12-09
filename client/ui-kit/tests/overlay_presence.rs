//! An overlay entering and leaving on `Presence` (docs/04 §7.3 rows 6–9, §7.2.5, §11.2), in a
//! headless window with frames delivered by hand: it enters and moves away from its trigger;
//! it fades out where it is, closed at once (Tab never lands in it); under reduce motion it
//! keeps the fade at `duration-reduced` and drops only the movement (v1 dropped it at once);
//! a modal's scrim fades in on its own time and out with it; only the overlay's own view asks
//! for frames; zeroed motion is instant; while it fades nothing in it takes a press, but the
//! window beside and under it takes presses and the wheel; closed mid-entrance it fades from
//! its end; opened again while fading, it starts afresh. v1's two `Exit` tests are rewritten
//! here.

mod overlay_support;

use gpui::{Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::motion::Phase;
use overlay_support::{
    Host, activate, bounds, focused, frame, open, open_by_keyboard, press, settle,
};

fn open_popover(host: &gpui::Entity<Host>, cx: &mut VisualTestContext) {
    host.update_in(cx, |h, window, cx| h.open("Popover", window, cx));
    cx.run_until_parked();
}

fn trigger_bottom(host: &gpui::Entity<Host>, cx: &mut VisualTestContext) -> gpui::Pixels {
    host.read_with(cx, |h, _| h.trigger("Popover").bounds.get().bottom())
}

fn gap(cx: &mut VisualTestContext) -> gpui::Pixels {
    cx.update(|_, cx| cx.theme().space.s1)
}

fn ms(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_millis()).expect("a short duration")
}

/// Tabs once round the window from `from`; panics if focus lands on a control named `inside`.
fn tab_round_avoids(cx: &mut VisualTestContext, from: &str, inside: &str) {
    for _ in 0..50 {
        let at = press(cx, "tab");
        assert!(
            !at.starts_with(inside),
            "Tab reached {at} in the closed overlay"
        );
        if at == from {
            return;
        }
    }
    panic!("Tab never came back to {from}");
}

#[gpui::test]
fn an_overlay_enters_then_fades_out_where_it_is_and_tab_never_lands_in_it(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    open_by_keyboard(cx, "Popover");
    let seen = host.read_with(cx, |h, _| h.seen.clone());
    let first = seen.last();
    assert_eq!(first.panel.phase, Phase::Entering);
    assert!(first.opacity() < 0.5 && first.closer > gpui::Pixels::ZERO);
    let (rest, start) = (trigger_bottom(&host, cx) + gap(cx), first.closer);
    let entering = bounds(cx, "popover").expect("drawn");
    assert_eq!(
        entering.top(),
        rest - start,
        "it starts closer to its trigger"
    );

    settle(cx);
    assert_eq!(seen.last().panel.phase, Phase::Present);
    assert_eq!(
        bounds(cx, "popover").expect("drawn").top(),
        rest,
        "and moves away"
    );

    // Closed at once for everything that asks, but still drawn while it fades, where it is…
    assert_eq!(press(cx, "escape"), "trigger:Popover");
    let leaving = seen.last();
    assert_eq!((leaving.open, leaving.panel.phase), (false, Phase::Exiting));
    assert_eq!(bounds(cx, "popover").expect("fading").top(), rest);
    // …never a place Tab goes, while the clock stands still…
    tab_round_avoids(cx, "trigger:Popover", "popover:");
    assert!(bounds(cx, "popover").is_some(), "the clock stood still");
    // …and gone once it has faded.
    settle(cx);
    assert!(bounds(cx, "popover").is_none(), "gone");
    assert!(seen.last().is_gone());
}

#[gpui::test]
fn reduce_motion_keeps_the_fade_and_drops_only_the_movement(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let reduced = cx.update(|_, cx| cx.theme().motion.duration.reduced);
    open_popover(&host, cx);
    let seen = host.read_with(cx, |h, _| h.seen.clone());
    let first = seen.last();
    assert_eq!(
        (first.panel.phase, first.panel.reduced),
        (Phase::Entering, true)
    );
    assert_eq!(first.closer, gpui::Pixels::ZERO, "no movement");
    let rest = trigger_bottom(&host, cx) + gap(cx);
    assert_eq!(
        bounds(cx, "popover").expect("drawn").top(),
        rest,
        "at its place"
    );

    frame(cx, ms(reduced.enter) / 2);
    let half = seen.last().opacity();
    assert!(half > 0.0 && half < 1.0, "fading in: {half}");
    frame(cx, ms(reduced.enter));
    assert_eq!(seen.last().panel.phase, Phase::Present);

    // It fades out too, over duration-reduced: v1 dropped it at once.
    host.update_in(cx, |h, window, cx| h.popover.close(window, cx));
    cx.run_until_parked();
    assert_eq!(seen.last().panel.phase, Phase::Exiting);
    frame(cx, ms(reduced.exit) / 2);
    let half = seen.last().opacity();
    assert!(half > 0.0 && half < 1.0, "fading out: {half}");
    assert!(bounds(cx, "popover").is_some());
    frame(cx, ms(reduced.exit));
    assert!(bounds(cx, "popover").is_none(), "then gone");
}

#[gpui::test]
fn a_modals_scrim_fades_in_on_its_own_time_and_out_with_it(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    let (medium, large) = cx.update(|_, cx| {
        let d = &cx.theme().motion.duration;
        (d.medium, d.large)
    });
    assert!(large.enter > medium.enter, "the scrim is slower in");
    host.update_in(cx, |h, window, cx| h.open("Dialog", window, cx));
    cx.run_until_parked();
    let seen = host.read_with(cx, |h, _| h.seen.clone());
    let first = seen.last();
    let scrim = first.scrim.expect("a modal has a scrim");
    assert_eq!(
        (first.panel.phase, scrim.phase),
        (Phase::Entering, Phase::Entering)
    );
    assert!(
        first.offset.y > gpui::Pixels::ZERO,
        "the dialog rises from below"
    );

    frame(cx, ms(medium.enter) + 1);
    let shown = seen.last();
    assert_eq!(shown.panel.phase, Phase::Present);
    assert_eq!(shown.scrim.map(|s| s.phase), Some(Phase::Entering));
    settle(cx);

    host.update_in(cx, |h, window, cx| h.dialog.close(window, cx));
    cx.run_until_parked();
    frame(cx, ms(medium.exit) + 1);
    assert!(seen.last().is_gone(), "the scrim goes with its dialog");
    assert!(bounds(cx, "dialog").is_none());
}

#[gpui::test]
fn frames_are_asked_for_only_by_the_overlays_own_view(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    let region = host.read_with(cx, |h, _| h.region_renders.clone());
    open_popover(&host, cx);
    let seen = host.read_with(cx, |h, _| h.seen.clone());
    let (regions, panels) = (region.get(), seen.renders.get());
    let mut frames = 0;
    while frame(cx, 16) > 0 {
        frames += 1;
        assert!(frames < 100, "the entrance ends");
    }
    assert!(frames > 2, "it animated over {frames} frames");
    assert_eq!(seen.last().panel.phase, Phase::Present);
    assert!(
        seen.renders.get() >= panels + frames,
        "the overlay redrew each frame"
    );
    assert_eq!(region.get(), regions, "the cached region was never redrawn");
    assert_eq!(
        frame(cx, 16),
        0,
        "nothing asks for a frame once it is shown"
    );
}

#[gpui::test]
fn zeroed_motion_opens_and_closes_at_once_and_asks_for_no_frame(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    open_popover(&host, cx);
    let seen = host.read_with(cx, |h, _| h.seen.clone());
    assert_eq!(seen.last().panel.phase, Phase::Present);
    assert_eq!(frame(cx, 16), 0);
    host.update_in(cx, |h, window, cx| h.popover.close(window, cx));
    cx.run_until_parked();
    assert!(bounds(cx, "popover").is_none(), "gone at once");
    assert_eq!(frame(cx, 16), 0);
    assert!(!host.read_with(cx, |h, _| h.popover.is_open()));
}

#[gpui::test]
fn tab_into_a_fading_overlays_foreign_controls_ends_it_at_once(cx: &mut TestAppContext) {
    let (_host, cx) = open(cx, false);
    open_by_keyboard(cx, "Foreign");
    assert_eq!(focused(cx), "foreign:One");
    assert_eq!(press(cx, "escape"), "trigger:Foreign");
    assert!(bounds(cx, "foreign").is_some(), "fading out");
    // Its controls stay Tab stops (they aren't its own); if Tab reaches one, the overlay is
    // gone at once and focus goes back to where it was.
    tab_round_avoids(cx, "trigger:Foreign", "foreign:");
    assert!(
        bounds(cx, "foreign").is_none(),
        "gone, with the clock still"
    );
}

#[gpui::test]
fn a_fading_popover_takes_no_press_but_the_window_takes_presses_and_the_wheel(
    cx: &mut TestAppContext,
) {
    let (host, cx) = open(cx, false);
    open_by_keyboard(cx, "Popover");
    settle(cx);
    assert_eq!(press(cx, "escape"), "trigger:Popover");
    let panel = bounds(cx, "popover").expect("fading");

    // A press on the fading panel reaches neither its controls nor what is under it.
    let pick = cx.debug_bounds("popover:Pick").expect("its button");
    cx.simulate_click(pick.center(), Modifiers::none());
    assert!(bounds(cx, "popover").is_some(), "Pick didn't answer");
    assert!(!host.read_with(cx, |h, _| h.dialog.is_open() || h.popover.is_open()));

    // A press beside it reaches the page.
    let behind = host.read_with(cx, |h, _| h.trigger("Behind").bounds.get());
    assert!(!panel.contains(&behind.center()), "beside the panel");
    cx.simulate_click(behind.center(), Modifiers::none());
    assert_eq!(host.read_with(cx, |h, _| h.behind), 1, "the page took it");

    // The wheel over the fading panel scrolls the page under it.
    cx.simulate_event(ScrollEvent {
        position: panel.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-200.))),
        ..Default::default()
    });
    cx.run_until_parked();
    let offset = host.read_with(cx, |h, _| h.page.offset());
    assert!(offset.y < px(0.), "the page scrolled: {offset:?}");
}

#[gpui::test]
fn closed_mid_entrance_it_fades_out_from_its_end(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    open_by_keyboard(cx, "Popover");
    frame(cx, 16);
    let seen = host.read_with(cx, |h, _| h.seen.clone());
    let entering = seen.last();
    assert_eq!(entering.panel.phase, Phase::Entering);
    assert!(entering.opacity() < 1.0);

    assert_eq!(press(cx, "escape"), "trigger:Popover");
    let leaving = seen.last();
    assert_eq!((leaving.open, leaving.panel.phase), (false, Phase::Exiting));
    assert!(
        leaving.opacity() > entering.opacity(),
        "the entrance jumped to its end: {} then {}",
        entering.opacity(),
        leaving.opacity()
    );
    assert_eq!(leaving.closer, gpui::Pixels::ZERO, "at its place");
    settle(cx);
    assert!(bounds(cx, "popover").is_none(), "then gone");
    assert_eq!(focused(cx), "trigger:Popover");
}

#[gpui::test]
fn opened_again_while_it_fades_it_starts_afresh(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    open_by_keyboard(cx, "Popover");
    settle(cx);
    assert_eq!(press(cx, "escape"), "trigger:Popover");
    assert!(bounds(cx, "popover").is_some(), "fading");

    activate(cx, "enter");
    assert!(host.read_with(cx, |h, _| h.popover.is_open()));
    assert_eq!(focused(cx), "popover:One", "focus in the new one");
    let seen = host.read_with(cx, |h, _| h.seen.clone());
    let first = seen.last();
    assert_eq!((first.open, first.panel.phase), (true, Phase::Entering));
    settle(cx);
    assert_eq!(seen.last().panel.phase, Phase::Present);
    assert_eq!(press(cx, "escape"), "trigger:Popover");
    settle(cx);
    assert!(bounds(cx, "popover").is_none());
}
