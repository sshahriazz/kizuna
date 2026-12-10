//! The shortcut sheet in a headless window (docs/04 §9.9 *Shortcut sheet*, §11.2): ⌘/ opens it
//! with focus in its filter and closes it again; typing filters the one registry's list, and a
//! live region says how many shortcuts match, or that none do; the arrows move from the filter
//! through the rows and back, the row with focus scrolls into view; Esc clears the filter, then
//! closes it and focus goes back; a rebinding shows at once; its foot goes to Settings; under
//! reduce motion it is in place at once.

mod panels_support;
mod shortcut_sheet_support;

use gpui::{Pixels, TestAppContext, VisualTestContext, px};
use kizuna_ui_kit::shortcut_sheet::{Group, found, groups};
use kizuna_ui_kit::shortcuts::{self, ShortcutRegistry};
use panels_support::{a11y, activate, bounds, focused, press, walk};
use shortcut_sheet_support::{is_open, names, open};

/// The sheet's list as the registry has it now, on this OS.
fn listed(cx: &mut VisualTestContext) -> Vec<Group> {
    cx.update(|_, cx| groups(cx.global::<ShortcutRegistry>(), cx.platform_info().os))
}

fn options(cx: &mut VisualTestContext) -> Vec<String> {
    names(&a11y(cx), "ListBoxOption")
}

/// Within a pixel (layout rounds).
fn inside(row: gpui::Bounds<Pixels>, view: gpui::Bounds<Pixels>) -> bool {
    row.top() + px(1.) >= view.top() && row.bottom() <= view.bottom() + px(1.)
}

#[gpui::test]
fn secondary_slash_opens_it_with_focus_in_the_filter_and_closes_it_again(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    assert_eq!(press(cx, "secondary-/"), "field:Shortcut filter");
    assert!(is_open(&host, cx));
    let tree = a11y(cx);
    assert_eq!(names(&tree, "Dialog"), ["Keyboard shortcuts"]);
    assert_eq!(names(&tree, "ListBox"), ["Keyboard shortcuts"]);
    let all = listed(cx);
    let categories: Vec<&str> = all.iter().map(|g| g.category).collect();
    let groups = names(&tree, "Group");
    assert!(
        categories.iter().all(|c| groups.iter().any(|g| g == c)),
        "a group per category, named by it: {groups:?}"
    );
    let spoken: Vec<String> = all
        .iter()
        .flat_map(|g| g.rows.iter().map(|r| r.spoken.to_string()))
        .collect();
    assert_eq!(names(&tree, "ListBoxOption"), spoken, "every row, in order");
    assert!(
        spoken[0].starts_with("Show keyboard shortcuts, "),
        "{spoken:?}"
    );
    // Again: it closes, and focus goes back to the button.
    assert_eq!(press(cx, "secondary-/"), "host:trigger");
    assert!(!is_open(&host, cx));
}

#[gpui::test]
fn typing_filters_and_a_live_region_says_how_many_or_that_none_match(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, false);
    press(cx, "secondary-/");
    cx.simulate_input("bigger");
    let shown = options(cx);
    assert!(!shown.is_empty(), "something matches");
    assert!(
        shown.iter().all(|o| o.to_lowercase().contains("bigger")),
        "{shown:?}"
    );
    let status = names(&a11y(cx), "Status");
    assert_eq!(status, [found(shown.len()).to_string()]);
    // A word that matches nothing: no rows, and the line that says so, read out.
    cx.simulate_input("zz");
    assert!(options(cx).is_empty());
    assert_eq!(
        names(&a11y(cx), "Status"),
        ["No shortcuts match \u{201c}biggerzz\u{201d}. Try another word."]
    );
}

#[gpui::test]
fn the_filter_matches_categories_and_keys_too(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, false);
    press(cx, "secondary-/");
    cx.simulate_input("accessibility");
    let rows: Vec<String> = listed(cx)
        .into_iter()
        .filter(|g| g.category == "Accessibility")
        .flat_map(|g| g.rows.into_iter().map(|r| r.spoken.to_string()))
        .collect();
    assert_eq!(options(cx), rows, "the whole category");
    assert_eq!(names(&a11y(cx), "Group"), ["Accessibility"]);
}

#[gpui::test]
fn arrows_move_from_the_filter_through_the_rows_and_back(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, false);
    press(cx, "secondary-/");
    let all = listed(cx);
    let labels: Vec<String> = all
        .iter()
        .flat_map(|g| g.rows.iter().map(|r| format!("option:{}", r.label)))
        .collect();
    assert_eq!(press(cx, "down"), labels[0], "↓ moves into the list");
    assert_eq!(press(cx, "down"), labels[1]);
    assert_eq!(press(cx, "up"), labels[0]);
    assert_eq!(
        press(cx, "up"),
        "field:Shortcut filter",
        "↑ on the first row: back"
    );
    assert_eq!(
        press(cx, "enter"),
        labels[0],
        "Enter moves into the list too"
    );
    assert_eq!(press(cx, "end"), *labels.last().expect("rows"));
    assert_eq!(press(cx, "home"), labels[0]);
    // One Tab stop for the list; the sheet keeps Tab inside.
    assert_eq!(
        walk(cx, "tab", 4),
        [
            "shortcut-sheet:keybindings",
            "sheet:close",
            "field:Shortcut filter",
            labels[0].as_str(),
        ]
    );
}

#[gpui::test]
fn the_row_with_focus_scrolls_into_view(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, false);
    press(cx, "secondary-/");
    let all = listed(cx);
    let ids: Vec<&str> = all
        .iter()
        .flat_map(|g| g.rows.iter().map(|r| r.id))
        .collect();
    let (first, last) = (ids[0], *ids.last().expect("rows"));
    press(cx, "down");
    let view = bounds(cx, "shortcut-sheet-scroll").expect("the list is drawn");
    let below = bounds(cx, last).expect("the last row is laid out");
    assert!(!inside(below, view), "the list is longer than the sheet");
    press(cx, "end");
    let shown = bounds(cx, last).expect("drawn");
    assert!(
        inside(shown, view),
        "End brings the last row into view: {shown:?} in {view:?}"
    );
    press(cx, "home");
    let top = bounds(cx, first).expect("drawn");
    assert!(
        inside(top, view),
        "Home goes back to the top: {top:?} in {view:?}"
    );
}

#[gpui::test]
fn esc_clears_the_filter_then_closes_and_focus_goes_back(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    press(cx, "secondary-/");
    let every = options(cx).len();
    cx.simulate_input("text");
    assert!(options(cx).len() < every);
    assert_eq!(
        press(cx, "escape"),
        "field:Shortcut filter",
        "the text clears"
    );
    assert!(is_open(&host, cx));
    assert_eq!(options(cx).len(), every, "everything again");
    assert_eq!(press(cx, "escape"), "host:trigger", "then it closes");
    assert!(!is_open(&host, cx));
    // On a row, Esc closes at once.
    press(cx, "secondary-/");
    press(cx, "down");
    assert_eq!(press(cx, "escape"), "host:trigger");
    assert!(!is_open(&host, cx));
}

#[gpui::test]
fn a_rebinding_shows_at_once(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, false);
    press(cx, "secondary-/");
    cx.update(|_, cx| shortcuts::rebind(cx, "kit.text-bigger", "secondary-shift-b"))
        .expect("a free binding");
    cx.run_until_parked();
    let row = listed(cx)
        .into_iter()
        .flat_map(|g| g.rows)
        .find(|r| r.id == "kit.text-bigger")
        .expect("listed");
    assert_eq!(row.keys.len(), 1);
    assert!(row.keys[0].shown.ends_with('B'), "{:?}", row.keys);
    assert!(
        options(cx).contains(&row.spoken.to_string()),
        "the sheet says {:?}",
        row.spoken
    );
}

#[gpui::test]
fn its_foot_goes_to_settings_and_closes_it(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    press(cx, "secondary-/");
    press(cx, "tab");
    assert_eq!(press(cx, "tab"), "shortcut-sheet:keybindings");
    activate(cx, "enter");
    assert_eq!(host.read_with(cx, |h, _| h.keybindings.get()), 1);
    assert!(!is_open(&host, cx));
    assert_eq!(focused(cx), "host:trigger");
}

#[gpui::test]
fn under_reduce_motion_it_is_in_place_at_once(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, true);
    cx.update(|_, cx| kizuna_ui_kit::a11y::set_reduce_motion(true, cx));
    let viewport = cx.update(|window, _| window.viewport_size());
    press(cx, "secondary-/");
    let first = bounds(cx, "sheet").expect("drawn");
    assert!(
        (first.right() - viewport.width).abs() < px(1.),
        "no slide: {first:?}"
    );
    panels_support::settle(cx);
    assert_eq!(bounds(cx, "sheet"), Some(first), "it only faded in");
}
