//! The shell's panes in a headless window (moved from v1's app shell tests onto a small
//! fixture): splitters by keyboard and by pointer, the main pane kept readable at every
//! width, the compact window's sidebar over the main pane and F6 into it, panes opening and
//! closing on the pane spring with the main pane laid out once, a closing pane giving focus
//! back, and what screen readers hear
//! (docs/04 §5, §5.1, §7.3 rows 1–4, §9.5, §11).

mod shell_support;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::{SizeClass, WindowClass};
use kizuna_ui_kit::shell::{PaneSizes, TitleKind, pane_header};
use kizuna_ui_kit::theme::Preferences;
use serde_json::Value;
use shell_support::{
    DETAILS, MAIN, SIDEBAR, Shell, activate, focused, frame, layout, line, open, press, resize,
    sizes, tab_to, width,
};

fn region(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<&'static str> {
    cx.update(|window, cx| shell.read(cx).regions.current(window, cx))
}

fn peeking(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| s.peek)
}

#[gpui::test]
fn splitters_resize_by_keyboard_and_the_sidebar_collapses_with_enter(cx: &mut TestAppContext) {
    // Wide enough for the widest sidebar and the panel side by side.
    let (shell, cx) = open(cx, 1400.0, true);
    let l = layout(cx);
    let step = l.splitter_key_step;
    let sidebar = |cx: &mut VisualTestContext| sizes(&shell, cx).sidebar_width(&l);
    tab_to(cx, "splitter:Sidebar width");
    press(cx, "right");
    assert_eq!(sidebar(cx), l.sidebar + step);
    assert_eq!(width(cx, SIDEBAR), Some(l.sidebar + step));
    press(cx, "left");
    press(cx, "left");
    assert_eq!(sidebar(cx), l.sidebar - step);
    press(cx, "home");
    assert_eq!(sidebar(cx), l.sidebar_min);
    press(cx, "end");
    assert_eq!(sidebar(cx), l.sidebar_max);

    // Enter collapses it; the splitter stays (and keeps focus) to bring it back, at the width
    // it had.
    activate(cx, "enter");
    assert!(sizes(&shell, cx).sidebar_collapsed);
    assert_eq!(width(cx, SIDEBAR), None);
    assert_eq!(focused(cx), "splitter:Sidebar width");
    activate(cx, "enter");
    assert!(!sizes(&shell, cx).sidebar_collapsed);
    assert_eq!(width(cx, SIDEBAR), Some(l.sidebar_max));
    // ⌘⇧D collapses and restores too.
    press(cx, "secondary-shift-d");
    assert_eq!(width(cx, SIDEBAR), None);
    press(cx, "secondary-shift-d");
    assert_eq!(width(cx, SIDEBAR), Some(l.sidebar_max));

    // The right panel's splitter is on its left edge: ← widens it.
    press(cx, "secondary-.");
    tab_to(cx, "splitter:Details width");
    press(cx, "left");
    assert_eq!(sizes(&shell, cx).right_width(&l), l.panel + step);
    assert_eq!(width(cx, DETAILS), Some(l.panel + step));
    press(cx, "end");
    assert_eq!(
        sizes(&shell, cx).right_width(&l),
        l.panel_min,
        "End: the splitter's far end"
    );
    activate(cx, "enter");
    assert!(sizes(&shell, cx).right_open, "the panel isn't collapsible");
}

#[gpui::test]
fn dragging_a_splitter_resizes_and_snaps_the_sidebar_shut(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, 1200.0, true);
    let l = layout(cx);
    let drag = |cx: &mut VisualTestContext, dx: f32| {
        let from = cx
            .debug_bounds("sidebar-splitter")
            .expect("the splitter")
            .center();
        let to = point(from.x + px(dx), from.y);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    };
    drag(cx, 40.0);
    assert_eq!(sizes(&shell, cx).sidebar, Some(l.sidebar + px(40.0)));
    assert_eq!(width(cx, SIDEBAR), Some(l.sidebar + px(40.0)));
    drag(cx, 500.0);
    assert_eq!(
        sizes(&shell, cx).sidebar,
        Some(l.sidebar_max),
        "held to its range"
    );
    drag(cx, -300.0);
    assert!(sizes(&shell, cx).sidebar_collapsed, "dragged shut");
    assert_eq!(width(cx, SIDEBAR), None);
    drag(cx, 150.0);
    assert!(!sizes(&shell, cx).sidebar_collapsed, "dragged back out");
    assert_eq!(sizes(&shell, cx).sidebar, Some(l.sidebar_min));
}

#[gpui::test]
fn the_main_pane_stays_readable_at_every_width(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, 1400.0, true);
    let l = layout(cx);
    let line = line(cx);
    shell.update(cx, |s, cx| {
        s.sizes.sidebar = Some(l.sidebar_max);
        s.sizes.right = Some(l.panel_max);
        s.sizes.right_open = true;
        cx.notify();
    });
    for w in [1400.0, 1250.0, 1150.0, 1050.0, 950.0, 900.0, 800.0, 700.0] {
        resize(cx, px(w));
        let main = width(cx, MAIN).expect("the main pane");
        // Medium windows can't always fit the minimum beside the narrowest sidebar: then the
        // main pane gets everything else.
        let best = (px(w) - l.rail - line - l.sidebar_min).min(l.main_min);
        assert!(main >= best - px(0.5), "{w} px window: main pane {main}");
        let details = cx.debug_bounds(DETAILS).expect("the panel shows");
        assert!(
            details.right() <= px(w + 0.5),
            "{w} px: the panel is inside the window"
        );
    }
    // The chosen sizes never change by themselves.
    assert_eq!(sizes(&shell, cx).sidebar, Some(l.sidebar_max));
    assert_eq!(sizes(&shell, cx).right, Some(l.panel_max));
}

#[gpui::test]
fn compact_windows_open_the_sidebar_over_the_main_pane(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, 500.0, true);
    assert!(width(cx, SIDEBAR).is_none(), "behind the rail");

    // F6 still reaches the hidden sidebar (§5.1): it opens over the main pane with focus in it.
    press(cx, "f6");
    assert!(peeking(&shell, cx));
    assert_eq!(region(&shell, cx), Some(SIDEBAR));
    let main = cx.debug_bounds(MAIN).expect("the main pane");
    let sidebar = cx.debug_bounds(SIDEBAR).expect("the sidebar shows");
    assert!(
        sidebar.left() < main.right() && sidebar.right() > main.left(),
        "over the main pane"
    );
    assert_eq!(
        sizes(&shell, cx),
        PaneSizes::default(),
        "peeking is not a saved choice"
    );
    // Esc closes it, and focus goes to the main pane.
    press(cx, "escape");
    assert!(!peeking(&shell, cx));
    assert_eq!(region(&shell, cx), Some(MAIN));
    assert!(width(cx, SIDEBAR).is_none());

    // ⌘⇧D opens it too; a click on the scrim beside it closes it.
    press(cx, "secondary-shift-d");
    assert!(peeking(&shell, cx));
    let beside = point(main.right() - px(4.0), main.center().y);
    cx.simulate_mouse_down(beside, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(beside, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(!peeking(&shell, cx), "the scrim closed it");
    assert_eq!(region(&shell, cx), Some(MAIN), "focus left with it");

    // Over the main pane it is a non-modal overlay (§11.2): Tab past its end, or F6, closes it
    // and focus goes on to the main pane.
    press(cx, "secondary-shift-d");
    if focused(cx) != "button:sidebar" {
        press(cx, "tab");
    }
    assert_eq!(focused(cx), "button:sidebar");
    press(cx, "tab");
    assert!(!peeking(&shell, cx), "Tab out closed it");
    assert_eq!(region(&shell, cx), Some(MAIN));
    press(cx, "secondary-shift-d");
    assert_eq!(region(&shell, cx), Some(SIDEBAR));
    press(cx, "f6");
    assert!(!peeking(&shell, cx), "F6 out closed it");
    assert_eq!(region(&shell, cx), Some(MAIN));

    // The right panel opens over everything, full width; Esc closes it.
    press(cx, "secondary-.");
    let details = width(cx, DETAILS).expect("the panel shows");
    assert!(
        (f32::from(details) - 500.0).abs() < 0.5,
        "full width: {details}"
    );
    press(cx, "escape");
    assert!(!sizes(&shell, cx).right_open);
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

#[gpui::test]
fn panes_open_and_close_on_a_spring_and_the_main_pane_lays_out_once(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, 1200.0, false);
    let start = width(cx, MAIN).expect("the main pane");
    let full = width(cx, SIDEBAR).expect("the sidebar");

    // Closing: the content fades first, so the surface is still open…
    press(cx, "secondary-shift-d");
    assert_eq!(width(cx, SIDEBAR), Some(full), "the content fades first");
    let before = main_renders(&shell, cx);
    let seen = run(cx);
    // …then it narrows inside its slot while the main pane stays as it is…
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
    // …and once it is shut the main pane widens, at once.
    assert_eq!(seen.last().map(|s| s.0), Some(None));
    assert_eq!(width(cx, MAIN), Some(start + full));
    assert!(
        main_renders(&shell, cx) - before <= 1,
        "the main pane laid out once"
    );

    // Opening: the main pane narrows at once and the surface widens in its slot.
    press(cx, "secondary-shift-d");
    assert_eq!(
        width(cx, MAIN),
        Some(start),
        "the slot is full width at once"
    );
    let before = main_renders(&shell, cx);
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

/// The aria fields of the node labelled `label` in the window's accessibility tree.
fn node(cx: &mut VisualTestContext, label: &str) -> Value {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap_or_else(|| panic!("an accessibility tree"));
    let tree: Value = serde_json::from_str(&json).unwrap_or_else(|e| panic!("valid JSON: {e}"));
    tree["nodes"]
        .as_object()
        .and_then(|nodes| nodes.values().find(|n| n["aria"]["label"] == label))
        .map(|n| n["aria"].clone())
        .unwrap_or_else(|| panic!("{label} in {json}"))
}

#[gpui::test]
fn screen_readers_hear_each_splitter_and_its_value(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, 1400.0, true);
    let l = layout(cx);
    press(cx, "secondary-.");
    let sidebar = node(cx, "Sidebar width");
    assert_eq!(sidebar["role"], "Splitter");
    assert_eq!(sidebar["orientation"], "Vertical");
    let value = |v: Pixels| Value::from(f64::from(f32::from(v)));
    assert_eq!(sidebar["numeric_value"], value(l.sidebar));
    assert_eq!(sidebar["numeric_value_step"], value(l.splitter_key_step));
    assert_eq!(sidebar["min_numeric_value"], 0.0, "it collapses");
    assert_eq!(sidebar["max_numeric_value"], value(l.sidebar_max));
    let details = node(cx, "Details width");
    assert_eq!(details["numeric_value"], value(l.panel));
    assert_eq!(details["min_numeric_value"], value(l.panel_min));
    assert_eq!(details["max_numeric_value"], value(l.panel_max));
    assert!(sizes(&shell, cx).right_open);
}

/// A pane header alone in a window.
struct Header;

impl Render for Header {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            div().debug_selector(|| "header".into()).child(
                pane_header("members", "Members", 2)
                    .kind(TitleKind::Pane)
                    .count(1284)
                    .subtitle("topic", "Who is here"),
            ),
        )
    }
}

#[gpui::test]
fn the_pane_header_is_heard_with_its_count_and_is_shorter_in_short_windows(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (_, cx) = cx.add_window_view(|_, _| Header);
    let class = |short| WindowClass {
        width: SizeClass::Medium,
        short,
    };
    let height =
        |cx: &mut VisualTestContext| cx.debug_bounds("header").expect("the header").size.height;
    cx.simulate_resize(size(px(800.0), px(700.0)));
    cx.run_until_parked();
    let tall = cx.update(|_, cx| cx.theme().pane_header(class(false)));
    assert_eq!(height(cx), tall);
    // A short window takes compact density's header (§5.1).
    cx.simulate_resize(size(px(800.0), px(500.0)));
    cx.run_until_parked();
    let short = cx.update(|_, cx| cx.theme().pane_header(class(true)));
    assert_eq!(height(cx), short);
    assert!(short <= tall);

    let heading = node(cx, "Members, 1,284");
    assert_eq!(heading["role"], "Heading");
    assert_eq!(heading["level"], 2);
    assert_eq!(node(cx, "Who is here")["role"], "Label");
}
