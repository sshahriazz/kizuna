//! K21's dates and times in a headless window (docs/04 §9.3, §11.2): a date picked by the
//! keyboard alone, the calendar's grid as screen readers hear it (its weekdays, its weeks as
//! rows, its days as cells, the keyboard's day current), paging by month and year, a date
//! typed into the field (and one that can't be read), and the time field's segments.

mod calendar_support;

use calendar_support::{
    activate, day, field_text, focused, is_open, on_button, open, open_calendar, press, snapshot,
    time, type_text,
};
use gpui::TestAppContext;
use kizuna_ui_kit::a11y::{Node, Snapshot};

/// The node with `role` and `label`, which must be there.
fn node<'a>(tree: &'a Snapshot, role: &str, label: &str) -> &'a Node {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("{role} \"{label}\" in\n{}", tree.root.outline()))
}

/// Every node with `role`, in the tree's order.
fn all<'a>(tree: &'a Snapshot, role: &str) -> Vec<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .filter(|node| node.role == role)
        .collect()
}

/// The label of the node heard as current (the grid's active descendant).
fn current(tree: &Snapshot) -> Option<String> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.states.iter().any(|s| s == "current"))
        .and_then(|node| node.label.clone())
}

fn has(node: &Node, state: &str) -> bool {
    node.states.iter().any(|s| s == state)
}

// The Done-when: a date picked by the keyboard alone.

#[gpui::test]
fn a_date_is_picked_by_the_keyboard_alone(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    open_calendar(&view, cx);
    assert_eq!(focused(cx), "calendar:Due date", "focus goes to the grid");
    let tree = snapshot(cx);
    assert_eq!(
        current(&tree).as_deref(),
        Some("Thursday, 10 December 2026, today"),
        "the keyboard's day starts on today and is heard"
    );
    press(cx, "right right");
    let tree = snapshot(cx);
    assert_eq!(
        current(&tree).as_deref(),
        Some("Saturday, 12 December 2026")
    );
    press(cx, "enter");
    assert!(!is_open(&view, cx), "picking closes the popover");
    assert!(on_button(&view, cx), "focus goes back to the button");
    assert_eq!(field_text(&view, cx), "12/12/2026");
    let dates = view.read_with(cx, |b, _| b.dates.clone());
    assert_eq!(dates, vec![Some(day(2026, 12, 12))]);
    let tree = snapshot(cx);
    let button = node(&tree, "Button", "Choose a date, 12 December 2026");
    assert!(has(button, "collapsed"), "{button:?}");
    // Open again: the calendar shows the chosen day, heard selected, the cursor on it.
    activate(cx, "enter");
    let tree = snapshot(cx);
    let chosen = node(&tree, "GridCell", "Saturday, 12 December 2026");
    assert!(
        has(chosen, "selected") && has(chosen, "current"),
        "{chosen:?}"
    );
    // Esc closes it without picking; focus goes back to the button.
    press(cx, "escape");
    assert!(!is_open(&view, cx));
    assert!(on_button(&view, cx));
    assert_eq!(view.read_with(cx, |b, _| b.dates.len()), 1);
}

// What screen readers hear.

#[gpui::test]
fn the_calendar_is_heard_as_a_grid_of_weeks_and_days_with_its_cursor(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    open_calendar(&view, cx);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    node(&tree, "Dialog", "Choose a date");
    node(&tree, "Group", "Due date");
    // December 2026 starts on a Tuesday: five weeks under the weekdays.
    let grid = node(&tree, "Grid", "December 2026");
    assert!(has(grid, "6 rows") && has(grid, "7 columns"), "{grid:?}");
    let weekdays: Vec<String> = all(&tree, "ColumnHeader")
        .iter()
        .filter_map(|n| n.label.clone())
        .collect();
    let week = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    assert_eq!(weekdays, week, "the weekdays in full, Monday first");
    let rows = all(&tree, "Row");
    assert_eq!(rows.len(), 6, "the weekdays' row and five weeks");
    for (i, row) in rows.iter().enumerate() {
        assert!(has(row, &format!("row {}", i + 1)), "{row:?}");
    }
    let days = all(&tree, "GridCell");
    assert_eq!(days.len(), 35);
    // The days around the month are cells too, named in full.
    node(&tree, "GridCell", "Monday, 30 November 2026");
    node(&tree, "GridCell", "Sunday, 3 January 2027");
    let today = node(&tree, "GridCell", "Thursday, 10 December 2026, today");
    assert!(has(today, "current") && has(today, "column 4"), "{today:?}");
    let currents = days.iter().filter(|d| has(d, "current")).count();
    assert_eq!(currents, 1, "one day is the cursor");
}

#[gpui::test]
fn the_keys_move_the_cursor_by_days_weeks_months_and_years(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    open_calendar(&view, cx);
    let heard = |cx: &mut gpui::VisualTestContext, keys: &str| {
        press(cx, keys);
        current(&snapshot(cx)).unwrap_or_default()
    };
    assert_eq!(heard(cx, "down"), "Thursday, 17 December 2026");
    assert_eq!(heard(cx, "home"), "Monday, 14 December 2026");
    assert_eq!(heard(cx, "end"), "Sunday, 20 December 2026");
    assert_eq!(heard(cx, "up left"), "Saturday, 12 December 2026");
    // A month on: the grid is named for its month.
    assert_eq!(heard(cx, "pagedown"), "Tuesday, 12 January 2027");
    node(&snapshot(cx), "Grid", "January 2027");
    assert_eq!(heard(cx, "shift-pagedown"), "Wednesday, 12 January 2028");
    assert_eq!(
        heard(cx, "shift-pageup pageup"),
        "Saturday, 12 December 2026"
    );
    assert_eq!(
        focused(cx),
        "calendar:Due date",
        "the grid keeps focus throughout"
    );
    assert!(is_open(&view, cx));
}

// Typing a date.

#[gpui::test]
fn a_typed_date_is_read_on_enter_and_a_wrong_one_is_marked(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    assert_eq!(press(cx, "tab tab"), "field:Due date");
    type_text(cx, "3/1/2027");
    press(cx, "enter");
    let dates = view.read_with(cx, |b, _| b.dates.clone());
    assert_eq!(dates, vec![Some(day(2027, 1, 3))]);
    assert_eq!(
        field_text(&view, cx),
        "03/01/2027",
        "written as the locale writes it"
    );
    // The calendar opens on the typed day.
    press(cx, "tab");
    activate(cx, "enter");
    let tree = snapshot(cx);
    assert_eq!(current(&tree).as_deref(), Some("Sunday, 3 January 2027"));
    press(cx, "escape");
    assert!(on_button(&view, cx));
}

#[gpui::test]
fn a_typed_date_that_cant_be_read_marks_the_field(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    assert_eq!(press(cx, "tab tab"), "field:Due date");
    let error = |cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |b, cx| {
            let editor = b.picker.read(cx).editor().read(cx);
            editor.error().map(ToString::to_string)
        })
    };
    // 31 February is no day.
    type_text(cx, "31/2/2027");
    press(cx, "enter");
    assert_eq!(error(cx).as_deref(), Some("Type a date like 10/12/2026."));
    assert!(
        view.read_with(cx, |b, _| b.dates.is_empty()),
        "nothing changed"
    );
    // Leaving the field reads it too; emptied, the field is fine again.
    for _ in 0.."31/2/2027".len() {
        press(cx, "backspace");
    }
    assert_eq!(field_text(&view, cx), "");
    press(cx, "tab");
    assert!(on_button(&view, cx));
    assert_eq!(error(cx), None);
    assert!(view.read_with(cx, |b, _| b.dates.is_empty()));
}

// The time field.

#[gpui::test]
fn the_time_field_is_one_stop_with_its_segments_inside(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    assert_eq!(press(cx, "tab tab tab tab"), "time:Start time");
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let field = node(&tree, "TimeInput", "Start time");
    let segments: Vec<Option<String>> = field
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "SpinButton")
        .map(|(_, n)| n.label.clone())
        .collect();
    let names = [Some("Hour".to_owned()), Some("Minute".to_owned())];
    assert_eq!(segments, names, "a 24-hour clock has no AM or PM");
    assert_eq!(
        current(&tree).as_deref(),
        Some("Hour"),
        "the hour is selected first"
    );
    // ↑ steps the hour; → moves to the minute; digits type two at a time.
    press(cx, "up");
    press(cx, "right");
    assert_eq!(current(&snapshot(cx)).as_deref(), Some("Minute"));
    press(cx, "4 5");
    press(cx, "left 1 4");
    let start = view.read_with(cx, |b, cx| b.start.read(cx).time());
    assert_eq!(start, time(14, 45));
    let times = view.read_with(cx, |b, _| b.times.clone());
    assert_eq!(times.first(), Some(&("Start time", time(10, 30))));
    assert_eq!(times.last(), Some(&("Start time", time(14, 45))));
    // Tab leaves: one stop.
    assert_eq!(press(cx, "tab"), "time:End time");
}

#[gpui::test]
fn a_twelve_hour_field_sets_its_period_by_letter(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    assert_eq!(press(cx, "tab tab tab tab tab"), "time:End time");
    node(&snapshot(cx), "TimeInput", "End time");
    press(cx, "right right p");
    let end = view.read_with(cx, |b, cx| b.end.read(cx).time());
    assert_eq!(end, time(21, 30));
    let tree = snapshot(cx);
    let period = node(&tree, "SpinButton", "AM or PM");
    assert!(has(period, "current"), "{period:?}");
    press(cx, "a");
    assert_eq!(
        view.read_with(cx, |b, cx| b.end.read(cx).time()),
        time(9, 30)
    );
}

#[gpui::test]
fn a_time_field_that_is_off_is_passed_by_and_takes_nothing(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let start = view.read_with(cx, |b, _| b.start.clone());
    press(cx, "tab tab tab tab");
    start.update(cx, |field, cx| field.set_disabled(true, cx));
    // Turned off under the keys: they change nothing.
    press(cx, "up");
    assert_eq!(start.read_with(cx, |f, _| f.time()), time(9, 30));
    // And Tab goes past it.
    assert_eq!(press(cx, "tab"), "time:End time");
    let tree = snapshot(cx);
    let field = node(&tree, "TimeInput", "Start time");
    assert!(!field.focusable, "{field:?}");
    assert_ne!(press(cx, "shift-tab"), "time:Start time");
}
