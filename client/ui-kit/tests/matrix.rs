//! K21's permission matrix in a headless window (docs/04 §9.4 *Permission matrix*): a grid of
//! rows, each a row header naming the permission and a cell per role holding a checkbox named
//! "Manage channels, Admin"; the keyboard's box heard as current; Space, Enter and a click
//! toggling it; the owner's locked role refusing.

use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, Modifiers,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, TestAppContext,
    VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::table::{MatrixCursor, MatrixEvent, MatrixRole, PermissionMatrix};
use kizuna_ui_kit::theme::{self, Mode, Preferences};

const PERMISSIONS: [&str; 3] = ["See channels", "Send messages", "Manage channels"];
const OWNER: usize = 0;

struct Bench {
    root: FocusHandle,
    matrix: Entity<PermissionMatrix>,
    events: Vec<MatrixEvent>,
    _events: Subscription,
}

impl Bench {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let permissions: Vec<SharedString> = PERMISSIONS.iter().map(|&p| p.into()).collect();
        let roles = vec![
            MatrixRole::new("Owner").locked(),
            MatrixRole::new("Admin"),
            MatrixRole::new("Member"),
        ];
        let matrix = cx.new(|cx| {
            let mut m = PermissionMatrix::new("Who can do what", permissions, roles, cx);
            for p in 0..PERMISSIONS.len() {
                m.set_granted(p, OWNER, true, cx);
            }
            m
        });
        let events = cx.subscribe(&matrix, |this, _, event: &MatrixEvent, _| {
            this.events.push(*event);
        });
        Self {
            root,
            matrix,
            events: Vec::new(),
            _events: events,
        }
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let page = div()
            .track_focus(&self.root)
            .size_full()
            .p(px(16.))
            .child(div().w(px(560.)).child(self.matrix.clone()));
        focus::window_keys(page)
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Bench>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
    let (view, cx) = cx.add_window_view(Bench::new);
    cx.update(|window, _| window.set_window_title("Roles"));
    cx.simulate_resize(size(px(640.), px(480.)));
    cx.run_until_parked();
    cx.simulate_mouse_move(point(px(620.), px(460.)), None, Modifiers::none());
    settle(cx);
    (view, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..125 {
        cx.executor().advance_clock(Duration::from_millis(16));
        let ran = cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        if ran == 0 {
            return;
        }
    }
}

fn press(cx: &mut VisualTestContext, keys: &str) -> String {
    cx.simulate_keystrokes(keys);
    settle(cx);
    cx.update(|window, cx| {
        focus::focused_name(window, cx).map_or_else(|| "nothing".to_owned(), |n| n.to_string())
    })
}

fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

fn node<'a>(tree: &'a Snapshot, role: &str, label: &str) -> &'a Node {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("{role} \"{label}\" in\n{}", tree.root.outline()))
}

fn has(node: &Node, state: &str) -> bool {
    node.states.iter().any(|s| s == state)
}

/// The label of the node heard as current.
fn current(cx: &mut VisualTestContext) -> Option<String> {
    let tree = snapshot(cx);
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| has(node, "current"))
        .and_then(|node| node.label.clone())
}

fn events(view: &Entity<Bench>, cx: &mut VisualTestContext) -> Vec<MatrixEvent> {
    view.read_with(cx, |b, _| b.events.clone())
}

fn toggled(permission: usize, role: usize, granted: bool) -> MatrixEvent {
    MatrixEvent::Toggled {
        permission,
        role,
        granted,
    }
}

#[gpui::test]
fn the_matrix_is_heard_as_a_grid_of_permissions_by_role(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    assert_eq!(press(cx, "tab"), "matrix:Who can do what");
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let grid = node(&tree, "Grid", "Who can do what");
    assert!(has(grid, "4 rows") && has(grid, "4 columns"), "{grid:?}");
    let owner = node(&tree, "ColumnHeader", "Owner");
    assert!(has(owner, "column 2"), "{owner:?}");
    node(&tree, "RowHeader", "Manage channels");
    let cell = node(&tree, "GridCell", "Send messages, Admin");
    assert!(has(cell, "column 3"), "{cell:?}");
    let owned = node(&tree, "CheckBox", "See channels, Owner");
    assert!(
        has(owned, "toggled true") && has(owned, "current"),
        "{owned:?}"
    );
    let not_yet = node(&tree, "CheckBox", "See channels, Admin");
    assert!(has(not_yet, "toggled false"), "{not_yet:?}");
}

#[gpui::test]
fn the_keys_move_and_toggle_and_the_owner_is_locked(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    press(cx, "tab");
    // The owner's box refuses.
    press(cx, "space");
    assert!(events(&view, cx).is_empty());
    press(cx, "right space");
    assert_eq!(current(cx).as_deref(), Some("See channels, Admin"));
    press(cx, "cmd-down enter");
    assert_eq!(current(cx).as_deref(), Some("Manage channels, Member"));
    press(cx, "home");
    let cursor = view.read_with(cx, |b, cx| b.matrix.read(cx).cursor());
    assert_eq!(
        cursor,
        MatrixCursor {
            permission: 2,
            role: 0,
        }
    );
    // A click toggles the box under it and moves the cursor there.
    let at = cx
        .debug_bounds("matrix-cell-1-1")
        .expect("the cell is drawn")
        .center();
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
    assert_eq!(current(cx).as_deref(), Some("Send messages, Admin"));
    let told = vec![
        toggled(0, 1, true),
        toggled(2, 2, true),
        toggled(1, 1, true),
    ];
    assert_eq!(events(&view, cx), told);
    let granted = view.read_with(cx, |b, cx| b.matrix.read(cx).is_granted(1, 1));
    assert!(granted);
}

#[gpui::test]
fn a_box_locked_alone_refuses_and_its_neighbours_dont(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let matrix = view.read_with(cx, |b, _| b.matrix.clone());
    cx.update(|_, cx| matrix.update(cx, |m, cx| m.set_locked(0, 1, true, cx)));
    settle(cx);
    assert!(view.read_with(cx, |_, cx| matrix.read(cx).is_locked(0, 1)));
    press(cx, "tab right space");
    assert_eq!(current(cx).as_deref(), Some("See channels, Admin"));
    assert!(events(&view, cx).is_empty(), "the locked box refuses");
    press(cx, "down space");
    assert_eq!(events(&view, cx), vec![toggled(1, 1, true)]);
    cx.update(|_, cx| matrix.update(cx, |m, cx| m.set_locked(0, 1, false, cx)));
    press(cx, "up space");
    assert_eq!(
        events(&view, cx),
        vec![toggled(1, 1, true), toggled(0, 1, true)]
    );
}
