//! The pane motion's unit tests, at fixed times.

use std::time::Duration;

use gpui::px;

use super::*;
use crate::Theme;
use crate::tokens::{Density, Identity, Variant};

const MS: Duration = Duration::from_millis(1);

fn motion() -> Motion {
    Theme::new(Identity::ALL[0], Variant::Light, Density::Comfortable, 1.0).motion
}

#[test]
fn a_pane_shown_at_first_is_open_at_once() {
    let m = motion();
    let t0 = Instant::now();
    let mut pane = PaneMotion::new();
    let frame = pane.frame_at(Placement::Docked(px(300.0)), &m, t0, false);
    let frame = frame.expect("drawn");
    assert_eq!((frame.open, frame.content), (1.0, 1.0));
    let mut shut = PaneMotion::new();
    assert_eq!(shut.frame_at(Placement::Hidden, &m, t0, false), None);
}

#[test]
fn a_docked_pane_widens_then_its_content_fades_in_and_closes_backwards() {
    let m = motion();
    let t0 = Instant::now();
    let docked = Placement::Docked(px(300.0));
    let mut pane = PaneMotion::new();
    pane.frame_at(Placement::Hidden, &m, t0, false);
    let start = pane.frame_at(docked, &m, t0, false).expect("opening");
    assert_eq!(start.content, 0.0, "the content waits for delay-content");
    assert!(start.interactive);
    let mid = pane
        .frame_at(docked, &m, t0 + MS * 80, false)
        .expect("opening");
    assert!(mid.open > 0.0 && mid.open < 1.0, "on its way: {}", mid.open);
    let mut t = t0 + MS * 80;
    for _ in 0..200 {
        t += MS * 16;
        pane.frame_at(docked, &m, t, false);
    }
    let open = pane.frame_at(docked, &m, t, false).expect("open");
    assert_eq!((open.open, open.content), (1.0, 1.0));

    // Closing (D2): the content fades out as the surface narrows, together…
    let first = pane
        .frame_at(Placement::Hidden, &m, t, false)
        .expect("closing");
    assert!(!first.interactive, "a closing pane takes no clicks");
    assert_eq!(first.placement, docked, "drawn where it was");
    let fade_out = m.duration.small.exit;
    let early = pane
        .frame_at(Placement::Hidden, &m, t + fade_out / 2, false)
        .expect("closing");
    assert!(
        early.content > 0.0 && early.content < 1.0,
        "fading: {}",
        early.content
    );
    assert!(early.open < 1.0, "already narrowing: {}", early.open);
    // …so the content has gone well before the surface has (no blank column waits).
    let later = pane
        .frame_at(Placement::Hidden, &m, t + fade_out + MS, false)
        .expect("still narrowing");
    assert_eq!(later.content, 0.0);
    assert!(later.open > 0.0 && later.open < 1.0, "{}", later.open);
    t += fade_out + MS;
    let mut gone = false;
    for _ in 0..200 {
        t += MS * 16;
        if pane.frame_at(Placement::Hidden, &m, t, false).is_none() {
            gone = true;
            break;
        }
    }
    assert!(gone, "it closes and stops drawing");
}

#[test]
fn under_reduce_motion_a_docked_pane_fades_at_full_width_both_ways() {
    let m = motion();
    let t0 = Instant::now();
    let docked = Placement::Docked(px(300.0));
    let mut pane = PaneMotion::new();
    pane.frame_at(Placement::Hidden, &m, t0, true);
    let first = pane.frame_at(docked, &m, t0, true).expect("open");
    assert_eq!(first.open, 1.0, "no slide");
    assert!(first.content < 1.0, "the reduced fade in");
    let t = t0 + m.duration.reduced.enter * 2;
    let open = pane.frame_at(docked, &m, t, true).expect("open");
    assert!(open.at_rest());
    pane.frame_at(Placement::Hidden, &m, t, true);
    let leaving = pane
        .frame_at(Placement::Hidden, &m, t + m.duration.reduced.exit / 2, true)
        .expect("fading out");
    assert_eq!(leaving.open, 1.0, "at full width");
    assert!(leaving.content < 1.0 && !leaving.interactive);
    let t = t + MS + m.duration.reduced.exit * 2;
    assert_eq!(pane.frame_at(Placement::Hidden, &m, t, true), None);
}

#[test]
fn a_pane_resized_across_a_breakpoint_is_there_at_once() {
    let m = motion();
    let t0 = Instant::now();
    let (docked, over) = (Placement::Docked(px(300.0)), Placement::Overlay(px(300.0)));
    let mut pane = PaneMotion::new();
    let open = pane.frame_at(docked, &m, t0, false).expect("open");
    assert!(open.at_rest());
    // Narrower: over the main pane, its scrim there at once (no fade replays).
    let moved = pane.frame_at(over, &m, t0 + MS, false).expect("over");
    assert_eq!((moved.open, moved.scrim, moved.content), (1.0, 1.0, 1.0));
    assert!(moved.at_rest(), "{moved:?}");
    // Wider again: beside it, the content there at once.
    let back = pane
        .frame_at(docked, &m, t0 + MS * 2, false)
        .expect("docked");
    assert!(back.at_rest(), "{back:?}");
    // And a compact window's sheet, the same.
    let sheet = Placement::Sheet(px(500.0));
    let up = pane.frame_at(sheet, &m, t0 + MS * 3, false).expect("sheet");
    assert!(up.at_rest(), "{up:?}");
}

#[test]
fn settling_ends_a_run_at_once() {
    let m = motion();
    let t0 = Instant::now();
    let docked = Placement::Docked(px(300.0));
    let mut pane = PaneMotion::new();
    pane.frame_at(Placement::Hidden, &m, t0, false);
    pane.frame_at(docked, &m, t0, false);
    pane.settle(docked, t0 + MS * 30);
    let open = pane
        .frame_at(docked, &m, t0 + MS * 30, false)
        .expect("open");
    assert!(open.at_rest(), "{open:?}");
    pane.frame_at(Placement::Hidden, &m, t0 + MS * 40, false);
    pane.settle(Placement::Hidden, t0 + MS * 50);
    assert_eq!(
        pane.frame_at(Placement::Hidden, &m, t0 + MS * 50, false),
        None
    );
}

#[test]
fn a_sheet_rises_from_the_bottom_and_leaves_fading_where_it_is() {
    let m = motion();
    let t0 = Instant::now();
    let sheet = Placement::Sheet(px(500.0));
    let mut pane = PaneMotion::new();
    pane.frame_at(Placement::Hidden, &m, t0, false);
    pane.frame_at(sheet, &m, t0, false);
    let mid = pane
        .frame_at(sheet, &m, t0 + MS * 60, false)
        .expect("rising");
    assert!(mid.open > 0.0 && mid.open < 1.0, "{}", mid.open);
    assert_eq!(mid.opacity, 1.0, "it comes in opaque");
    assert!(mid.scrim > 0.0);
    let mut t = t0 + MS * 60;
    for _ in 0..100 {
        t += MS * 16;
        pane.frame_at(sheet, &m, t, false);
    }
    assert!(pane.frame_at(sheet, &m, t, false).expect("up").at_rest());
    // Leaving: it fades where it is, with its scrim, then is gone.
    let half = m.duration.large.exit / 2;
    pane.frame_at(Placement::Hidden, &m, t, false);
    let out = pane
        .frame_at(Placement::Hidden, &m, t + half, false)
        .expect("fading");
    assert_eq!(out.open, 1.0, "it doesn't move");
    assert!(out.opacity > 0.0 && out.opacity < 1.0, "{}", out.opacity);
    let t = t + m.duration.large.exit + MS * 16;
    assert_eq!(pane.frame_at(Placement::Hidden, &m, t, false), None);
    // Shown again, it rises from the bottom again.
    pane.frame_at(sheet, &m, t, false);
    let again = pane
        .frame_at(sheet, &m, t + MS * 30, false)
        .expect("rising");
    assert!(again.open < 1.0, "{}", again.open);
}

#[test]
fn a_pane_over_the_main_pane_slides_and_under_reduce_motion_fades_in_place() {
    let m = motion();
    let t0 = Instant::now();
    let over = Placement::Overlay(px(300.0));
    let mut pane = PaneMotion::new();
    pane.frame_at(Placement::Hidden, &m, t0, false);
    pane.frame_at(over, &m, t0, false);
    let mid = pane
        .frame_at(over, &m, t0 + MS * 60, false)
        .expect("sliding");
    assert!(mid.open > 0.0 && mid.open < 1.0 && mid.opacity == 1.0);
    assert!(mid.scrim > 0.0, "the scrim fades in with it");
    assert_eq!(mid.content, 1.0, "its content doesn't fade");

    let mut reduced = PaneMotion::new();
    reduced.frame_at(Placement::Hidden, &m, t0, true);
    let first = reduced.frame_at(over, &m, t0, true).expect("fading");
    assert_eq!(first.open, 1.0, "at its open position");
    let half = m.duration.reduced.enter / 2;
    let mid = reduced.frame_at(over, &m, t0 + half, true).expect("fading");
    assert!(mid.opacity > 0.0 && mid.opacity < 1.0, "{}", mid.opacity);
    assert_eq!(mid.opacity, mid.scrim, "the pane and its scrim together");
}

#[test]
fn zeroed_motion_opens_and_closes_at_once() {
    let m = motion().zeroed();
    let t0 = Instant::now();
    let docked = Placement::Docked(px(300.0));
    let mut pane = PaneMotion::new();
    pane.frame_at(Placement::Hidden, &m, t0, false);
    let open = pane.frame_at(docked, &m, t0, false).expect("open");
    assert_eq!((open.open, open.content), (1.0, 1.0));
    assert_eq!(pane.frame_at(Placement::Hidden, &m, t0, false), None);
}
