//! The virtual list in a headless window (moved from v1's Gallery onto a small fixture, with
//! motion zeroed): it opens at the newest and lays out only what shows, loads history without
//! moving what you read, takes the keyboard, follows new rows at the bottom and counts them
//! when scrolled up, keeps the wheel to itself, estimates the rows it hasn't measured, lights
//! the keyboard's row for the keyboard only (Always show focus rings adds no plate), and tells
//! screen readers where each row is in the whole set.

mod list_support;

use gpui::TestAppContext;
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::virtual_list::{Jump, VirtualList, VirtualListEvent};
use list_support::history::{self, MESSAGES, PAGE};
use list_support::{
    edit, events, focused, list, open, page_offset, press, row_bounds, shows, tab_to_list, wheel,
};

const NEWEST: usize = MESSAGES - 1;

#[test]
fn messages_are_stable_and_vary() {
    let a = history::message(3_411);
    let b = history::message(3_411);
    assert_eq!(
        (a.author, a.time.clone(), a.text.clone()),
        (b.author, b.time, b.text)
    );
    // Runs by one author, and long messages, both occur.
    let groups = (1..1_000)
        .filter(|&p| history::message(p).starts_group)
        .count();
    assert!((200..900).contains(&groups), "{groups} groups");
    assert!((0..1_000).any(|p| history::message(p).text.split(' ').count() > 40));
    assert!(a.text.ends_with('.') && a.text.chars().next().is_some_and(char::is_uppercase));
}

#[gpui::test]
fn the_list_opens_at_the_newest_and_lays_out_only_what_shows(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    assert!(shows(cx, NEWEST), "newest message at the bottom");
    assert_eq!(
        list(&view, cx, |l| (l.total(), l.loaded(), l.first_loaded())),
        (MESSAGES, PAGE, MESSAGES - PAGE)
    );
    let on_screen = list(&view, cx, VirtualList::rows_on_screen);
    assert!(
        (5..40).contains(&on_screen.len()),
        "a screenful, not the page: {on_screen:?}"
    );
    assert_eq!(on_screen.last(), Some(&NEWEST));
    // Far rows were never drawn.
    assert!(row_bounds(cx, MESSAGES - PAGE).is_none());
    assert!(list(&view, cx, VirtualList::is_at_bottom));
    assert_eq!(list(&view, cx, VirtualList::jump), None);
}

#[gpui::test]
fn prepending_history_keeps_what_you_read_in_place(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    // Scrolled up a little: reading, not at the bottom.
    wheel(cx, 300.0);
    let reading = list(&view, cx, VirtualList::rows_on_screen);
    let anchor = reading[reading.len() / 2];
    let before = row_bounds(cx, anchor).expect("drawn");
    let page = page_offset(&view, cx);

    view.update(cx, |c, cx| c.list.update(cx, |l, cx| l.prepend(PAGE, cx)));
    // Known at once, before the next frame.
    assert_eq!(list(&view, cx, VirtualList::rows_on_screen), reading);
    cx.run_until_parked();
    assert_eq!(row_bounds(cx, anchor), Some(before), "no jump");
    assert_eq!(list(&view, cx, VirtualList::rows_on_screen), reading);
    assert_eq!(
        list(&view, cx, VirtualList::first_loaded),
        MESSAGES - 2 * PAGE
    );
    assert_eq!(page_offset(&view, cx), page, "the page stays still");
}

#[gpui::test]
fn scrolling_up_loads_older_pages_without_jumping(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let first = list(&view, cx, VirtualList::first_loaded);
    let mut loads = 0;
    for _ in 0..200 {
        let reading = list(&view, cx, VirtualList::rows_on_screen);
        let anchor = reading[0];
        let before = row_bounds(cx, anchor).expect("drawn");
        let loaded = list(&view, cx, VirtualList::loaded);
        wheel(cx, 400.0);
        if list(&view, cx, VirtualList::loaded) > loaded {
            loads += 1;
            // The wheel moved the view 400 px; the load moved it no further.
            let after = row_bounds(cx, anchor).expect("still drawn");
            let moved = f32::from(after.top() - before.top());
            assert!((moved - 400.0).abs() < 1.0, "{before:?} → {after:?}");
        }
        if loads == 2 {
            break;
        }
    }
    assert_eq!(loads, 2, "two older pages loaded");
    assert_eq!(list(&view, cx, VirtualList::first_loaded), first - 2 * PAGE);
    let asked = events(&view, cx);
    assert_eq!(
        asked
            .iter()
            .filter(|e| **e == VirtualListEvent::NeedOlder)
            .count(),
        2,
        "asked once per page: {asked:?}"
    );
}

#[gpui::test]
fn arrows_page_keys_home_and_end_move_between_messages(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    tab_to_list(cx);
    let active = |cx: &mut gpui::VisualTestContext| {
        list(&view, cx, VirtualList::active).expect("a message is active")
    };
    assert_eq!(active(cx), NEWEST, "arriving starts at the newest");

    // ↑ onto a message already in view moves nothing on screen.
    let still = row_bounds(cx, NEWEST).expect("drawn");
    press(cx, "up");
    assert_eq!(active(cx), NEWEST - 1);
    assert_eq!(row_bounds(cx, NEWEST), Some(still), "no scroll");

    // Far enough up, the active message is always brought into view.
    for n in 2..=60 {
        press(cx, "up");
        assert_eq!(active(cx), NEWEST - n);
        assert!(shows(cx, NEWEST - n), "message {} shows", NEWEST - n);
    }
    // ↓ onto the next message, already in view: nothing moves.
    let from = active(cx);
    let still = row_bounds(cx, from + 1).expect("drawn");
    press(cx, "down");
    assert_eq!(active(cx), from + 1);
    assert_eq!(row_bounds(cx, from + 1), Some(still), "no scroll");
    press(cx, "up");
    // Page Up moves a screenful, less one row kept for context.
    let screen = list(&view, cx, VirtualList::rows_on_screen).len();
    let from = active(cx);
    press(cx, "pageup");
    let paged = active(cx);
    assert_eq!(paged, from - (screen - 1));
    assert!(shows(cx, paged));
    // (The screenful is measured each time: rows cut off at an edge don't count.)
    let screen = list(&view, cx, VirtualList::rows_on_screen).len();
    press(cx, "pagedown");
    let paged_down = active(cx);
    assert_eq!(paged_down, paged + (screen - 1));
    assert!(shows(cx, paged_down));

    // End: the newest, back at the bottom.
    press(cx, "end");
    assert_eq!(active(cx), NEWEST);
    assert!(shows(cx, NEWEST));
    assert!(list(&view, cx, VirtualList::is_at_bottom));
    press(cx, "down");
    assert_eq!(active(cx), NEWEST, "stops at the end");

    // Home: the oldest loaded; nearing it loads the page before, and the active message stays
    // the same message.
    let oldest = list(&view, cx, VirtualList::first_loaded);
    press(cx, "home");
    assert_eq!(active(cx), oldest);
    assert!(shows(cx, oldest));
    assert!(
        list(&view, cx, VirtualList::first_loaded) < oldest,
        "older page loaded"
    );
    assert!(shows(cx, oldest), "and it did not move");
    // Far from the newest: the pill offers the way back. The list is one Tab stop.
    assert_eq!(list(&view, cx, VirtualList::jump), Some(Jump::Present));
    assert_eq!(press(cx, "tab"), "after");
}

#[gpui::test]
fn new_messages_follow_at_the_bottom_and_are_counted_when_scrolled_up(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    // At the bottom: the new message comes into view.
    edit(&view, cx, |l, cx| l.push(1, cx));
    assert!(shows(cx, NEWEST + 1));
    assert_eq!(list(&view, cx, VirtualList::jump), None);
    events(&view, cx);

    // Scrolled up: what you read stays; the count grows and the pill is told.
    wheel(cx, 600.0);
    let reading = list(&view, cx, VirtualList::rows_on_screen);
    edit(&view, cx, |l, cx| l.push(2, cx));
    assert_eq!(list(&view, cx, VirtualList::rows_on_screen), reading);
    assert_eq!(list(&view, cx, VirtualList::jump), Some(Jump::New(2)));
    assert!(events(&view, cx).contains(&VirtualListEvent::JumpChanged));
    assert!(!shows(cx, NEWEST + 3));

    // Back down (the pill), and new messages follow again.
    edit(&view, cx, VirtualList::jump_to_latest);
    assert!(shows(cx, NEWEST + 3));
    assert_eq!(list(&view, cx, VirtualList::jump), None);
    assert!(events(&view, cx).contains(&VirtualListEvent::JumpChanged));
    edit(&view, cx, |l, cx| l.push(1, cx));
    assert!(shows(cx, NEWEST + 4));
}

#[gpui::test]
fn the_wheel_over_the_list_never_scrolls_the_page(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let page = page_offset(&view, cx);
    let reading = list(&view, cx, VirtualList::rows_on_screen);
    wheel(cx, 300.0);
    assert_eq!(page_offset(&view, cx), page);
    assert_ne!(
        list(&view, cx, VirtualList::rows_on_screen),
        reading,
        "the list scrolled"
    );
    assert_eq!(focused(cx), "nothing", "the wheel takes no focus");
}

#[gpui::test]
fn rows_not_yet_measured_count_at_the_mean_height(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let estimate = list(&view, cx, VirtualList::row_estimate).expect("rows were drawn");
    let max = f32::from(list(&view, cx, VirtualList::scroll_max));
    // A screenful and the overdraw are measured; the rest of the page counts at the estimate.
    let rows = f32::from(estimate) * PAGE as f32;
    assert!(
        max > rows * 0.6 && max < rows * 1.4,
        "the bar counts the page: {max} for {PAGE} rows at {estimate:?}"
    );
    // Older rows loaded off screen while the reader is still grow the bar at once, before they
    // are ever drawn (loaded mid-scroll, they wait for it to settle: `virtual_list_hints.rs`).
    edit(&view, cx, |l, cx| l.prepend(PAGE, cx));
    let grown = f32::from(list(&view, cx, VirtualList::scroll_max)) - max;
    assert!(
        grown > rows * 0.6 && grown < rows * 1.4,
        "grew by {grown} for {PAGE} rows"
    );
    assert!(row_bounds(cx, MESSAGES - 2 * PAGE).is_none(), "never drawn");
}

#[gpui::test]
fn a_row_laid_out_again_moves_nothing_on_screen(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    wheel(cx, 300.0);
    let reading = list(&view, cx, VirtualList::rows_on_screen);
    let anchor = reading[reading.len() / 2];
    let before = row_bounds(cx, anchor).expect("drawn");
    edit(&view, cx, |l, cx| l.remeasure(reading[0], cx));
    assert_eq!(row_bounds(cx, anchor), Some(before));
    assert_eq!(list(&view, cx, VirtualList::rows_on_screen), reading);
}

#[gpui::test]
fn a_window_on_long_history_asks_for_newer_rows_and_the_latest(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    events(&view, cx);
    // The owner keeps a window: 1,000 newer rows aren't loaded.
    let before = list(&view, cx, VirtualList::first_loaded);
    edit(&view, cx, |l, cx| l.set_unloaded(before, 1_000, cx));
    assert_eq!(list(&view, cx, VirtualList::total), MESSAGES + 1_000);
    assert_eq!(list(&view, cx, VirtualList::jump), Some(Jump::Present));
    assert!(events(&view, cx).contains(&VirtualListEvent::NeedNewer));
    // Arrivals are counted, not loaded.
    edit(&view, cx, |l, cx| l.push(3, cx));
    assert_eq!(list(&view, cx, VirtualList::loaded), PAGE);
    assert_eq!(list(&view, cx, VirtualList::jump), Some(Jump::New(3)));
    // Back to the present: the owner is asked for the newest rows, and resets to them.
    edit(&view, cx, VirtualList::jump_to_latest);
    assert!(events(&view, cx).contains(&VirtualListEvent::NeedLatest));
    let total = list(&view, cx, VirtualList::total);
    edit(&view, cx, |l, cx| l.reset(total - PAGE, PAGE, cx));
    assert!(shows(cx, total - 1), "the newest shows");
    assert_eq!(list(&view, cx, VirtualList::jump), None);
}

#[gpui::test]
fn a_splice_above_keeps_what_you_read_and_the_keyboards_place(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    // Scrolled up, reading, with a row active.
    wheel(cx, 300.0);
    let reading = list(&view, cx, VirtualList::rows_on_screen);
    let anchor = reading[reading.len() / 2];
    let active = reading[1];
    edit(&view, cx, |l, cx| l.select(active, cx));
    let before = row_bounds(cx, anchor).expect("drawn");
    // The owner drops ten loaded rows far above and puts five back: everything after them is
    // five positions lower (and shows the same message there).
    view.update(cx, |c, cx| {
        c.skew.set(c.skew.get() + 5);
        c.list.update(cx, |l, cx| l.splice(0..10, 5, cx));
    });
    cx.run_until_parked();
    assert_eq!(list(&view, cx, VirtualList::total), MESSAGES - 5);
    assert_eq!(list(&view, cx, VirtualList::loaded), PAGE - 5);
    assert_eq!(row_bounds(cx, anchor - 5), Some(before), "nothing moved");
    assert_eq!(
        list(&view, cx, VirtualList::rows_on_screen),
        reading.iter().map(|p| p - 5).collect::<Vec<_>>()
    );
    assert_eq!(
        list(&view, cx, VirtualList::active),
        Some(active - 5),
        "the keyboard's place moved with its row"
    );
}

#[gpui::test]
fn a_deleted_row_off_screen_or_unanimated_goes_at_once(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    events(&view, cx);
    let reading = list(&view, cx, VirtualList::rows_on_screen);
    let gone = reading[reading.len() / 2];
    edit(&view, cx, |l, cx| l.remove(gone, cx));
    assert_eq!(events(&view, cx), [VirtualListEvent::Removed(gone)]);
    assert_eq!(list(&view, cx, VirtualList::total), MESSAGES - 1);
    // Off screen: taken out at once too.
    let far = MESSAGES - PAGE + 1;
    edit(&view, cx, |l, cx| l.remove(far, cx));
    assert_eq!(events(&view, cx), [VirtualListEvent::Removed(far)]);
    assert_eq!(list(&view, cx, VirtualList::loaded), PAGE - 2);
}

#[gpui::test]
fn screen_readers_hear_each_rows_place_in_the_whole_set(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx);
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree = Snapshot::parse(&json).expect("GPUI's dump");
    let nodes = tree.root.walk();
    let list = nodes
        .iter()
        .find(|(_, n)| n.role == "List")
        .expect("the list");
    assert_eq!(list.1.label.as_deref(), Some("Messages in #design"));
    let rows: Vec<_> = nodes
        .iter()
        .filter(|(_, n)| n.role == "ListItem")
        .map(|(_, n)| n)
        .collect();
    assert!(rows.len() < PAGE / 2, "only the rows drawn: {}", rows.len());
    let newest = rows.last().expect("rows");
    assert!(
        newest.states.contains(&format!("{MESSAGES} of {MESSAGES}")),
        "{:?}",
        newest.states
    );
    let m = history::message(NEWEST);
    assert_eq!(
        newest.label.as_deref(),
        Some(format!("{}, {}, {}", m.author, m.time, m.text).as_str())
    );
}

/// How many quads filled `bg-hover` lie inside the list's frame (a lit row plate).
fn lit_rows(cx: &mut gpui::VisualTestContext) -> usize {
    use kizuna_ui_kit::ActiveTheme as _;
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let frame = list_support::frame(cx);
    cx.update(|window, cx| {
        let hover = cx.theme().colors.bg_hover;
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .filter(|q| q.background.as_solid() == Some(hover))
            .filter(|q| {
                let y = q.bounds.origin.y.0 / scale;
                y >= f32::from(frame.top()) && y <= f32::from(frame.bottom())
            })
            .count()
    })
}

#[gpui::test]
fn with_rings_always_shown_a_click_never_lights_the_keyboards_row(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx);
    cx.update(|_, cx| kizuna_ui_kit::a11y::set_focus_rings(true, cx));
    let at = row_bounds(cx, NEWEST)
        .expect("the newest row shows")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    let below = list_support::frame(cx).bottom() + gpui::px(10.0);
    cx.simulate_mouse_move(gpui::point(at.x, below), None, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(focused(cx), "list:Messages in #design");
    assert_eq!(lit_rows(cx), 0, "a click: the ring only, no plate");
    press(cx, "up");
    assert!(lit_rows(cx) > 0, "the keyboard lights its row");
}
