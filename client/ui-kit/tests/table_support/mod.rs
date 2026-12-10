//! A headless window holding K21's data table (docs/04 §9.4 *Table*): a button before it, then
//! "Members", 100,000 made-up rows of nine columns (a person, their role, when they joined and
//! their messages, all sortable; their team, time zone, status and email; the row's actions)
//! in a box 600 by 400, wider than it, so it scrolls both ways. The bench counts the cells
//! drawn and records what the table tells its owner.

#![allow(dead_code)]

use std::cell::Cell as Shared;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Bounds, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    Modifiers, MouseButton, ParentElement as _, Pixels, Render, ScrollDelta, ScrollEvent,
    Styled as _, Subscription, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::avatar::Person;
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::focus;
use kizuna_ui_kit::table::{Cell, Column, DataTable, GridCursor, TableEvent};
use kizuna_ui_kit::theme::{self, Mode, Preferences};

/// The table's body rows.
pub const ROWS: usize = 100_000;
/// Its columns, in order.
pub const COLUMNS: [&str; 9] = [
    "Name",
    "Role",
    "Joined",
    "Messages",
    "Team",
    "Time zone",
    "Status",
    "Email",
    "Actions",
];
pub const ACTIONS: usize = 8;
const ROLES: [&str; 3] = ["Member", "Moderator", "Admin"];

fn columns() -> Vec<Column> {
    vec![
        Column::new(COLUMNS[0]).width(14.).grow().sortable(),
        Column::new(COLUMNS[1]).width(8.).sortable(),
        Column::new(COLUMNS[2]).width(8.).end().sortable(),
        Column::new(COLUMNS[3]).width(7.).end().sortable(),
        Column::new(COLUMNS[4]).width(10.),
        Column::new(COLUMNS[5]).width(10.),
        Column::new(COLUMNS[6]).width(8.),
        Column::new(COLUMNS[7]).width(16.),
        Column::new(COLUMNS[8]).width(4.).fixed(),
    ]
}

/// Member `row`'s name.
pub fn name(row: usize) -> String {
    format!("Member {row}")
}

/// What a screen reader hears for the cell at `row` and `column`.
pub fn heard(row: usize, column: usize) -> String {
    match column {
        0 => name(row),
        1 => ROLES[row % ROLES.len()].to_owned(),
        2 => format!("{} January 2026", row % 28 + 1),
        3 => (row * 7 % 1_000).to_string(),
        4 => format!("Team {}", row % 12),
        5 => "UTC+9".to_owned(),
        6 => "Active".to_owned(),
        7 => format!("member{row}@example.com"),
        _ => format!("Actions for {}", name(row)),
    }
}

fn cell(row: usize, column: usize) -> Cell {
    match column {
        0 => Cell::person(&Person::new(&format!("member-{row}"), name(row))),
        2 => Cell::number(format!("{:02}/01/2026", row % 28 + 1)).spoken(heard(row, 2)),
        3 => Cell::number(heard(row, 3)),
        ACTIONS => Cell::actions(heard(row, column)),
        _ => Cell::text(heard(row, column)),
    }
}

pub struct Bench {
    root: FocusHandle,
    before: FocusHandle,
    pub table: Entity<DataTable>,
    pub events: Vec<TableEvent>,
    /// Cells drawn so far.
    pub drawn: Rc<Shared<usize>>,
    _events: Subscription,
}

impl Bench {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let before = cx.focus_handle().tab_stop(true);
        focus::name(&before, "before", cx);
        let drawn = Rc::new(Shared::new(0));
        let count = Rc::clone(&drawn);
        let table = cx.new(|cx| {
            DataTable::new(
                "Members",
                columns(),
                ROWS,
                move |row, column, _, _| {
                    count.set(count.get() + 1);
                    cell(row, column)
                },
                cx,
            )
        });
        let events = cx.subscribe(&table, |this, _, event: &TableEvent, _| {
            this.events.push(*event);
        });
        Self {
            root,
            before,
            table,
            events: Vec::new(),
            drawn,
            _events: events,
        }
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let page = div()
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(16.))
            .child(button("before", "Before").focusable(&self.before))
            .child(
                div()
                    .debug_selector(|| "table-box".to_owned())
                    .w(px(600.))
                    .h(px(400.))
                    .child(self.table.clone()),
            );
        focus::window_keys(page)
    }
}

/// The bench in a headless window, light, with motion zeroed, the pointer off the table.
pub fn open(cx: &mut TestAppContext) -> (Entity<Bench>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
    let (view, cx) = cx.add_window_view(Bench::new);
    cx.update(|window, _| window.set_window_title("Table"));
    cx.simulate_resize(size(px(640.), px(960.)));
    cx.run_until_parked();
    cx.simulate_mouse_move(point(px(620.), px(940.)), None, Modifiers::none());
    settle(cx);
    (view, cx)
}

/// Frames 16 ms apart until nothing asks for one (at most two seconds).
pub fn settle(cx: &mut VisualTestContext) {
    for _ in 0..125 {
        cx.executor().advance_clock(Duration::from_millis(16));
        let ran = cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        if ran == 0 {
            return;
        }
    }
}

/// What has focus, by its focus name, or `"nothing"`.
pub fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        focus::focused_name(window, cx).map_or_else(|| "nothing".to_owned(), |n| n.to_string())
    })
}

/// Presses `keys` (GPUI's syntax), lets the frames settle and returns what has focus.
pub fn press(cx: &mut VisualTestContext, keys: &str) -> String {
    cx.simulate_keystrokes(keys);
    settle(cx);
    focused(cx)
}

/// Tab from the start of the window to the table.
pub fn enter_table(cx: &mut VisualTestContext) {
    assert_eq!(press(cx, "tab"), "before");
    assert_eq!(press(cx, "tab"), "table:Members");
}

/// The table's cursor.
pub fn cursor(view: &Entity<Bench>, cx: &mut VisualTestContext) -> GridCursor {
    view.read_with(cx, |b, cx| b.table.read(cx).cursor())
}

/// What the table told its owner so far.
pub fn events(view: &Entity<Bench>, cx: &mut VisualTestContext) -> Vec<TableEvent> {
    view.read_with(cx, |b, _| b.events.clone())
}

/// Column `column`'s width now.
pub fn width(view: &Entity<Bench>, cx: &mut VisualTestContext, column: usize) -> Pixels {
    view.read_with(cx, |b, cx| b.table.read(cx).column_width(column, cx))
}

/// Where `name` (a debug selector) was last drawn.
pub fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
}

pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).center();
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
}

/// Drags from `name`'s centre `dx` sideways and lets go.
pub fn drag(cx: &mut VisualTestContext, name: &'static str, dx: Pixels) {
    let at = bounds(cx, name).center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    settle(cx);
    let to = point(at.x + dx, at.y);
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    settle(cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    settle(cx);
}

/// The wheel over the table's middle, `dx` sideways and `dy` down the page.
pub fn wheel(cx: &mut VisualTestContext, dx: f32, dy: f32) {
    let middle = bounds(cx, "table-box").center();
    cx.simulate_mouse_move(middle, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position: middle,
        delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
        ..Default::default()
    });
    settle(cx);
}

/// The window's accessibility tree, as a screen reader hears it now.
pub fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// Every node with `role`, in the tree's order.
pub fn all<'a>(tree: &'a Snapshot, role: &str) -> Vec<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .filter(|node| node.role == role)
        .collect()
}

/// The labels of every node with `role`.
pub fn labels(tree: &Snapshot, role: &str) -> Vec<String> {
    all(tree, role)
        .into_iter()
        .filter_map(|node| node.label.clone())
        .collect()
}

/// The node with `role` and `label`, which must be there.
pub fn node<'a>(tree: &'a Snapshot, role: &str, label: &str) -> &'a Node {
    all(tree, role)
        .into_iter()
        .find(|node| node.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("{role} \"{label}\" in\n{}", tree.root.outline()))
}

/// The node heard as current (the grid's active descendant): its role and label.
pub fn current(cx: &mut VisualTestContext) -> Option<(String, String)> {
    let tree = snapshot(cx);
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.states.iter().any(|s| s == "current"))
        .map(|node| (node.role.clone(), node.label.clone().unwrap_or_default()))
}

pub fn has(node: &Node, state: &str) -> bool {
    node.states.iter().any(|s| s == state)
}
