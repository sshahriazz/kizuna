//! K21's data table in a headless window (docs/04 §9.4 *Table*, §11.2): 100,000 rows heard as
//! a grid (its counts, the header's column headers, each row and cell with its place) while
//! only the rows and columns on screen are drawn; the grid keys and the cursor screen readers
//! follow; sorting from the header, said in its name; selecting, activating and the row's
//! actions; resizing by keys and by drag; the wheel's sideways scroll. The frame budget at
//! 100,000 rows is the Gallery's `table` bench.

mod table_support;

use gpui::{TestAppContext, px};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::table::{GridCursor, SortDirection, TableEvent};
use table_support::{
    ACTIONS, COLUMNS, ROWS, all, click, current, cursor, drag, enter_table, events, has, heard,
    labels, name, node, open, press, settle, snapshot, wheel, width,
};

fn at(row: usize, column: usize) -> GridCursor {
    GridCursor { row, column }
}

/// The cell screen readers follow: a grid cell's words.
fn cell(row: usize, column: usize) -> Option<(String, String)> {
    Some(("GridCell".to_owned(), heard(row, column)))
}

// What screen readers hear, and what is drawn.

#[gpui::test]
fn a_hundred_thousand_rows_are_a_grid_and_only_those_on_screen_are_drawn(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    enter_table(cx);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let grid = node(&tree, "Grid", "Members");
    assert!(
        has(grid, "100001 rows") && has(grid, "9 columns"),
        "{grid:?}"
    );
    // The header row is row 1; its column headers are the columns on screen, with their places.
    let header = all(&tree, "Row")
        .into_iter()
        .find(|r| has(r, "row 1"))
        .expect("the header row");
    let headers = labels(&tree, "ColumnHeader");
    assert_eq!(headers[..4], COLUMNS[..4], "{headers:?}");
    assert!(
        !headers.contains(&COLUMNS[ACTIONS].to_owned()),
        "off to the side: not drawn"
    );
    assert!(header.children.iter().all(|c| c.role == "ColumnHeader"));
    let joined = node(&tree, "ColumnHeader", "Joined");
    assert!(has(joined, "column 3"), "{joined:?}");
    // Each body row is named by its first cell and counted from 2; every cell has words.
    let rows = all(&tree, "Row");
    assert!(rows.len() < 40, "only the rows on screen: {}", rows.len());
    let first = node(&tree, "Row", &name(0));
    assert!(has(first, "row 2"), "{first:?}");
    let role = node(&tree, "GridCell", &heard(0, 1));
    assert!(has(role, "column 2"), "{role:?}");
    for cell in all(&tree, "GridCell") {
        assert!(
            cell.label.as_deref().is_some_and(|l| !l.is_empty()),
            "{cell:?}"
        );
    }
    // A date is heard in words, written in figures.
    node(&tree, "GridCell", &heard(0, 2));
    let shown = view.read_with(cx, |b, cx| b.table.read(cx).rows_on_screen());
    assert_eq!(shown.start, 0);
    assert!(shown.len() < 20, "{shown:?}");
    // A frame draws the cells on screen (and the list's overdraw), not 100,000 rows' worth.
    let drawn = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |b, _| b.drawn.get());
    let before = drawn(cx);
    view.update(cx, |b, cx| b.table.update(cx, |_, cx| cx.notify()));
    settle(cx);
    let frame = drawn(cx) - before;
    assert!(frame > 0 && frame < 400, "cells drawn in a frame: {frame}");
}

#[gpui::test]
fn the_cursor_is_heard_as_the_current_cell(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    enter_table(cx);
    assert_eq!(
        cursor(&view, cx),
        at(1, 0),
        "the first body row's first cell"
    );
    assert_eq!(current(cx), cell(0, 0));
    press(cx, "down right");
    assert_eq!(cursor(&view, cx), at(2, 1));
    assert_eq!(current(cx), cell(1, 1));
    // Up to the header: the column's header is current.
    press(cx, "up up");
    assert_eq!(cursor(&view, cx), at(0, 1));
    assert_eq!(
        current(cx),
        Some(("ColumnHeader".to_owned(), "Role".to_owned()))
    );
    press(cx, "up");
    assert_eq!(cursor(&view, cx), at(0, 1), "the header is the top");
}

// The grid keys.

#[gpui::test]
fn the_grid_keys_reach_every_cell_and_bring_it_into_view(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    enter_table(cx);
    let scroll_x =
        |cx: &mut gpui::VisualTestContext| view.read_with(cx, |b, cx| b.table.read(cx).scroll_x());
    let shown = |cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |b, cx| b.table.read(cx).rows_on_screen())
    };
    // End: the row's last cell, scrolled into view sideways; Home back.
    press(cx, "end");
    assert_eq!(cursor(&view, cx), at(1, ACTIONS));
    assert!(
        scroll_x(cx) > px(0.),
        "the actions column is brought into view"
    );
    assert_eq!(current(cx), cell(0, ACTIONS));
    assert!(labels(&snapshot(cx), "ColumnHeader").contains(&"Actions".to_owned()));
    press(cx, "home");
    assert_eq!(cursor(&view, cx), at(1, 0));
    assert_eq!(scroll_x(cx), px(0.));
    // Ctrl+End: the last row's last cell, on screen.
    press(cx, "ctrl-end");
    assert_eq!(cursor(&view, cx), at(ROWS, ACTIONS));
    assert!(shown(cx).contains(&(ROWS - 1)), "{:?}", shown(cx));
    assert_eq!(current(cx), cell(ROWS - 1, ACTIONS));
    node(&snapshot(cx), "Row", &name(ROWS - 1));
    // Ctrl+Home: the first body row's first cell, the body at its top.
    press(cx, "ctrl-home");
    assert_eq!(cursor(&view, cx), at(1, 0));
    assert_eq!(shown(cx).start, 0);
    // Page Down: a screenful less a row, the cursor's row still on screen.
    press(cx, "pagedown");
    let row = cursor(&view, cx).row;
    assert!(row > 4, "a page is several rows: {row}");
    assert!(shown(cx).contains(&(row - 1)), "{:?}", shown(cx));
    press(cx, "pagedown pageup");
    assert_eq!(cursor(&view, cx).row, row);
    // ⌘↑ and ⌘↓ are Ctrl+Home and Ctrl+End.
    press(cx, "cmd-down");
    assert_eq!(cursor(&view, cx), at(ROWS, ACTIONS));
    press(cx, "cmd-up");
    assert_eq!(cursor(&view, cx), at(1, 0));
    assert_eq!(
        press(cx, "left"),
        "table:Members",
        "the grid keeps focus at its edges"
    );
    assert_eq!(cursor(&view, cx), at(1, 0));
}

// Sorting.

#[gpui::test]
fn a_header_sorts_by_enter_space_or_a_click_and_says_so(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    enter_table(cx);
    press(cx, "up enter");
    let ascending = TableEvent::Sorted {
        column: 0,
        direction: SortDirection::Ascending,
    };
    assert_eq!(events(&view, cx), vec![ascending]);
    node(&snapshot(cx), "ColumnHeader", "Name, sorted ascending");
    press(cx, "space");
    node(&snapshot(cx), "ColumnHeader", "Name, sorted descending");
    // Another column: it sorts ascending, and the first says nothing more.
    click(cx, "table-header-2");
    let tree = snapshot(cx);
    node(&tree, "ColumnHeader", "Joined, sorted ascending");
    node(&tree, "ColumnHeader", "Name");
    assert_eq!(
        cursor(&view, cx),
        at(0, 2),
        "a click moves the cursor there too"
    );
    // A column that doesn't sort: nothing.
    press(cx, "right right enter");
    assert_eq!(cursor(&view, cx), at(0, 4));
    assert_eq!(events(&view, cx).len(), 3, "{:?}", events(&view, cx));
}

// Selecting, activating and the row's actions.

#[gpui::test]
fn space_selects_enter_activates_and_the_actions_are_asked_for(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    enter_table(cx);
    press(cx, "down space");
    let tree = snapshot(cx);
    let row = node(&tree, "Row", &name(1));
    assert!(has(row, "selected"), "{row:?}");
    press(cx, "right enter");
    press(cx, "end enter");
    press(cx, "home shift-f10");
    assert_eq!(
        events(&view, cx),
        vec![
            TableEvent::Selected(1),
            TableEvent::Activated { row: 1, column: 1 },
            TableEvent::Actions { row: 1 },
            TableEvent::Actions { row: 1 },
        ]
    );
    // A click on a cell selects its row and moves the cursor there.
    click(cx, "table-cell-3-1");
    assert_eq!(cursor(&view, cx), at(4, 1));
    assert_eq!(events(&view, cx).last(), Some(&TableEvent::Selected(3)));
    let selected = view.read_with(cx, |b, cx| b.table.read(cx).selected());
    assert_eq!(selected, Some(3));
}

// Resizing.

#[gpui::test]
fn a_column_resizes_by_keys_and_by_drag_never_under_its_minimum(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    enter_table(cx);
    let step = cx.update(|_, cx| cx.theme().layout.splitter_key_step);
    let tree = snapshot(cx);
    let role = node(&tree, "ColumnHeader", "Role");
    assert!(has(role, "keys Alt+ArrowLeft Alt+ArrowRight"), "{role:?}");
    let before = width(&view, cx, 1);
    press(cx, "right alt-right");
    assert_eq!(width(&view, cx, 1), before + step);
    press(cx, "alt-left alt-left");
    assert_eq!(width(&view, cx, 1), before - step);
    assert_eq!(
        events(&view, cx).last(),
        Some(&TableEvent::Resized {
            column: 1,
            width: before - step,
        })
    );
    for _ in 0..40 {
        press(cx, "alt-left");
    }
    let least = width(&view, cx, 1);
    assert!(least > px(0.) && least < before - step, "{least:?}");
    press(cx, "alt-left");
    assert_eq!(width(&view, cx, 1), least, "never under its minimum");
    // A drag on Joined's handle: the width follows the pointer; the owner hears it at the end.
    let joined = width(&view, cx, 2);
    let heard_before = events(&view, cx).len();
    drag(cx, "table-resize-2", px(40.));
    assert_eq!(width(&view, cx, 2), joined + px(40.));
    let told = events(&view, cx);
    assert_eq!(told.len(), heard_before + 1, "{told:?}");
    assert_eq!(
        told.last(),
        Some(&TableEvent::Resized {
            column: 2,
            width: joined + px(40.),
        })
    );
}

// The wheel.

#[gpui::test]
fn the_wheel_scrolls_sideways_and_draws_the_columns_brought_on_screen(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    wheel(cx, -5_000., 0.);
    let scroll_x = view.read_with(cx, |b, cx| b.table.read(cx).scroll_x());
    assert!(scroll_x > px(0.), "{scroll_x:?}");
    let tree = snapshot(cx);
    let headers = labels(&tree, "ColumnHeader");
    assert!(headers.contains(&"Actions".to_owned()), "{headers:?}");
    assert!(!headers.contains(&"Name".to_owned()), "{headers:?}");
    // A row scrolled past its first column is still named by it.
    node(&tree, "Row", &name(0));
    // Down the page: the list's own scroll.
    wheel(cx, 0., -2_000.);
    let shown = view.read_with(cx, |b, cx| b.table.read(cx).rows_on_screen());
    assert!(shown.start > 0, "{shown:?}");
    let again = view.read_with(cx, |b, cx| b.table.read(cx).scroll_x());
    assert_eq!(
        again, scroll_x,
        "an up-and-down scroll keeps the sideways one"
    );
    wheel(cx, 5_000., 0.);
    let back = view.read_with(cx, |b, cx| b.table.read(cx).scroll_x());
    assert_eq!(back, px(0.));
}
