//! The shell's panes in motion, in a headless window: they open and close on the pane spring
//! with the main pane laid out once and their content drawn once, the moving edge drawn on the
//! pane's own surface, the right panel keeping its slot while it closes, nothing replayed
//! across a breakpoint, a compact sheet 85 % of the window tall, and a closing pane giving
//! focus back and taking none (docs/04 §5.1, §7.3 rows 1–5 and 16, §9.5).

mod shell_support;

use gpui::{Entity, TestAppContext, VisualTestContext, px};
use kizuna_ui_kit::prelude::*;
use shell_support::{
    DETAILS, MAIN, SIDEBAR, Shell, focused, frame, open, press, resize, tab_to, width,
};

fn region(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<&'static str> {
    cx.update(|window, cx| shell.read(cx).regions.current(window, cx))
}

fn main_renders(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    shell.read_with(cx, |s, _| s.main_renders.get())
}

/// Frames until nothing asks for another, with the sidebar's and the main pane's widths after
/// each.
fn run(cx: &mut VisualTestContext) -> Vec<(Option<Pixels>, Pixels)> {
    let mut seen = Vec::new();
    for _ in 0..300 {
        let ran = frame(cx, 16);
        seen.push((width(cx, SIDEBAR), width(cx, MAIN).expect("the main pane")));
        if ran == 0 {
            return seen;
        }
    }
    panic!("the pane never settled");
}

/// The moving edge's left, if the pane draws it this frame.
fn edge(cx: &mut VisualTestContext, selector: &'static str) -> Option<Pixels> {
    cx.debug_bounds(selector).map(|b| b.origin.x)
}

fn renders(
    cell: impl Fn(&Shell) -> usize,
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
) -> usize {
    shell.read_with(cx, |s, _| cell(s))
}

#[gpui::test]
fn panes_open_and_close_on_a_spring_and_the_main_pane_lays_out_once(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, 1200.0, false);
    let start = width(cx, MAIN).expect("the main pane");
    let full = width(cx, SIDEBAR).expect("the sidebar");
    let sidebar_renders = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        renders(|s| s.sidebar_renders.get(), shell, cx)
    };
    assert_eq!(
        edge(cx, "sidebar-edge"),
        None,
        "at rest the splitter draws the line"
    );

    // Closing: the surface narrows as the content fades (together: no blank column waits)…
    press(cx, "secondary-shift-d");
    let content_before = sidebar_renders(&shell, cx);
    let before = main_renders(&shell, cx);
    let mut edges = Vec::new();
    let mut seen = Vec::new();
    for _ in 0..300 {
        let ran = frame(cx, 16);
        seen.push((width(cx, SIDEBAR), width(cx, MAIN).expect("the main pane")));
        edges.extend(edge(cx, "sidebar-edge"));
        if ran == 0 {
            break;
        }
    }
    // …inside its slot while the main pane stays as it is…
    assert!(
        seen.iter()
            .any(|(s, _)| s.is_some_and(|s| s > px(0.) && s < full)),
        "it narrows: {seen:?}"
    );
    for (s, m) in &seen {
        if s.is_some() {
            assert_eq!(*m, start, "the main pane waits for the pane to close");
        }
    }
    // …its edge moving with it, toward the rail…
    assert!(edges.len() > 2, "the pane draws its moving edge: {edges:?}");
    assert!(
        edges.windows(2).all(|w| w[1] <= w[0]) && edges.first() > edges.last(),
        "the edge moves toward the rail: {edges:?}"
    );
    // …and once it is shut the main pane widens, at once.
    assert_eq!(seen.last().map(|s| s.0), Some(None));
    assert_eq!(width(cx, MAIN), Some(start + full));
    assert!(
        main_renders(&shell, cx) - before <= 1,
        "the main pane laid out once"
    );
    assert_eq!(
        sidebar_renders(&shell, cx),
        content_before,
        "the content isn't drawn again while it closes"
    );

    // Opening: the main pane narrows at once and the surface widens in its slot.
    press(cx, "secondary-shift-d");
    assert_eq!(
        width(cx, MAIN),
        Some(start),
        "the slot is full width at once"
    );
    let before = main_renders(&shell, cx);
    let content_before = sidebar_renders(&shell, cx);
    let seen = run(cx);
    assert!(
        seen.iter()
            .any(|(s, _)| s.is_some_and(|s| s > px(0.) && s < full)),
        "it widens: {seen:?}"
    );
    assert!(seen.iter().all(|(_, m)| *m == start));
    assert_eq!(seen.last().map(|s| s.0), Some(Some(full)));
    assert_eq!(
        main_renders(&shell, cx),
        before,
        "the main pane is not drawn again while the pane opens"
    );
    assert!(
        sidebar_renders(&shell, cx) - content_before <= 1,
        "the content is drawn once as it opens, not each frame"
    );
    assert_eq!(
        edge(cx, "sidebar-edge"),
        None,
        "at rest again, the splitter's line takes over"
    );

    // Under reduce motion the surface never slides: the content fades, then it is gone.
    cx.update(|_, cx| cx.set_reduce_motion(true));
    press(cx, "secondary-shift-d");
    let seen = run(cx);
    assert!(
        seen.iter().all(|(s, _)| s.is_none() || *s == Some(full)),
        "no slide: {seen:?}"
    );
    assert_eq!(seen.last().map(|s| s.0), Some(None));
}

#[gpui::test]
fn the_right_panel_keeps_its_slot_while_it_closes_and_its_content_draws_once(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = open(cx, 1400.0, false);
    let start = width(cx, MAIN).expect("the main pane");
    let details_renders = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        renders(|s| s.details_renders.get(), shell, cx)
    };

    press(cx, "secondary-.");
    let narrow = width(cx, MAIN).expect("the main pane");
    assert!(narrow < start, "it narrows at once");
    let content_before = details_renders(&shell, cx);
    let mut edges = Vec::new();
    for _ in 0..300 {
        let ran = frame(cx, 16);
        assert_eq!(width(cx, MAIN), Some(narrow), "the main pane lays out once");
        edges.extend(edge(cx, "details-edge"));
        if ran == 0 {
            break;
        }
    }
    assert!(
        edges.windows(2).all(|w| w[1] <= w[0]) && edges.len() > 2,
        "the edge widens toward the main pane: {edges:?}"
    );
    assert!(
        details_renders(&shell, cx) - content_before <= 1,
        "drawn once"
    );
    assert_eq!(
        edge(cx, "details-edge"),
        None,
        "the splitter's line at rest"
    );
    let open_edge = cx
        .debug_bounds("right-splitter")
        .map(|b| b.origin.x)
        .expect("the splitter");
    assert_eq!(
        edges.last(),
        Some(&open_edge),
        "the edge ends on the splitter's line"
    );

    // Closing: the splitter goes but its slot stays while the pane draws, so the main pane
    // widens once, when it has gone.
    press(cx, "secondary-.");
    let content_before = details_renders(&shell, cx);
    let mut drawn = Vec::new();
    for _ in 0..300 {
        let ran = frame(cx, 16);
        let pane = width(cx, DETAILS);
        if pane.is_some() {
            assert_eq!(width(cx, MAIN), Some(narrow), "the slot is kept: {drawn:?}");
        }
        drawn.push(pane);
        if ran == 0 {
            break;
        }
    }
    assert!(
        drawn.iter().filter(|w| w.is_some()).count() > 2,
        "{drawn:?}"
    );
    assert_eq!(width(cx, MAIN), Some(start), "then at once");
    assert_eq!(
        details_renders(&shell, cx),
        content_before,
        "not drawn again while it closes"
    );
}

#[gpui::test]
fn resizing_across_a_breakpoint_with_the_panel_open_replays_nothing(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, 1400.0, false);
    press(cx, "secondary-.");
    run(cx);
    assert!(
        shell
            .read_with(cx, |s, cx| s.right.read(cx).placement())
            .is_shown()
    );
    // Medium: over the main pane, there at once (no scrim fading in again).
    resize(cx, px(800.0));
    let over = shell.read_with(cx, |s, cx| s.right.read(cx).placement());
    assert!(over.is_over(), "{over:?}");
    frame(cx, 16);
    assert_eq!(frame(cx, 16), 0, "nothing animates");
    // Wide again: beside it, its content there at once.
    resize(cx, px(1400.0));
    frame(cx, 16);
    frame(cx, 16);
    assert_eq!(frame(cx, 16), 0, "nothing animates");
    // Compact: a sheet, also at once.
    resize(cx, px(500.0));
    let sheet = shell.read_with(cx, |s, cx| s.right.read(cx).placement());
    assert!(
        matches!(sheet, kizuna_ui_kit::shell::Placement::Sheet(_)),
        "{sheet:?}"
    );
    frame(cx, 16);
    assert_eq!(frame(cx, 16), 0, "nothing animates");
}

#[gpui::test]
fn a_closing_pane_gives_focus_to_the_main_pane_and_takes_none(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, 1200.0, false);
    let full = width(cx, SIDEBAR).expect("the sidebar");

    // Focus in the sidebar as it starts to close goes to the main pane, not nowhere.
    tab_to(cx, "button:sidebar");
    press(cx, "secondary-shift-d");
    assert_eq!(width(cx, SIDEBAR), Some(full), "still on screen, leaving");
    assert_eq!(focused(cx), "region:main", "the fallback");
    assert_eq!(region(&shell, cx), Some(MAIN));

    // While it leaves, Shift-Tab back past the splitter doesn't land in it.
    let mut seen = Vec::new();
    for _ in 0..6 {
        seen.push(press(cx, "shift-tab"));
    }
    assert!(
        seen.iter().all(|n| n != "button:sidebar" && n != "nothing"),
        "a leaving pane takes no Tab focus: {seen:?}"
    );
    assert!(
        seen.iter().any(|n| n == "region:main"),
        "Tab into it went to the fallback: {seen:?}"
    );
    assert_eq!(width(cx, SIDEBAR), Some(full), "it was leaving all along");
    run(cx);
    assert_eq!(width(cx, SIDEBAR), None);
    assert_ne!(focused(cx), "nothing");

    // Open again, it takes Tab focus as before.
    press(cx, "secondary-shift-d");
    tab_to(cx, "button:sidebar");
}

#[gpui::test]
fn in_a_compact_window_the_right_panel_rises_85_percent_of_the_height(cx: &mut TestAppContext) {
    let (_shell, cx) = open(cx, 1400.0, true);
    resize(cx, px(500.0));
    press(cx, "secondary-.");
    run(cx);
    let (fraction, viewport) = cx.update(|window, cx| {
        (
            cx.theme().layout.compact_sheet_height_fraction,
            window.viewport_size(),
        )
    });
    assert!((fraction - 0.85).abs() < f32::EPSILON, "the owner's 85 %");
    let sheet = cx.debug_bounds(DETAILS).expect("the sheet");
    let near = |a: Pixels, b: Pixels| (a - b).abs() < px(1.0);
    assert!(
        near(sheet.bottom(), viewport.height),
        "on the bottom: {sheet:?}"
    );
    assert!(
        near(sheet.size.height, viewport.height * fraction),
        "85 % of the window: {sheet:?} in {viewport:?}"
    );
    assert!(
        near(sheet.size.width, viewport.width),
        "full width: {sheet:?}"
    );
}
