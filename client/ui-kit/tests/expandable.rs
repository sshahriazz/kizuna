//! The expandable row in a headless window (docs/04 §9.4, §11): heard as a button, collapsed or
//! expanded; Enter and Space open and shut it; open, its details are a named well under it, and
//! a row with words for its open state ("Fewer details") says them. Focus stays on the row.

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, KeyUpEvent, Keystroke,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window, div,
};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::expandable::expandable_row;
use kizuna_ui_kit::focus::{on_open, window_keys};
use kizuna_ui_kit::text::mono;
use kizuna_ui_kit::theme::{self, Preferences};
use kizuna_ui_kit::traits::Clickable as _;

/// A screen's launch details: whether they are open, the row's Tab stop, and the root that
/// holds the keys when the window opens (K5).
struct Bench {
    open: bool,
    focus: FocusHandle,
    root: FocusHandle,
}

impl Bench {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        on_open(&root, window, cx);
        Self {
            open: false,
            focus: cx.focus_handle().tab_stop(true),
            root,
        }
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The kit's window keys: Tab moves focus.
        window_keys(div().id("bench").track_focus(&self.root).size_full()).child(
            expandable_row("details", "Details")
                .fewer("Fewer details")
                .expanded(self.open)
                .focusable(&self.focus)
                .on_click(cx.listener(|bench, _, _, cx| {
                    bench.open = !bench.open;
                    cx.notify();
                }))
                .child(mono("Connect to the server: waiting").readable("details-line")),
        )
    }
}

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Bench>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        theme::set_motion_zeroed(true, cx);
    });
    let (view, cx) = cx.add_window_view(Bench::new);
    cx.update(|window, _| window.set_window_title("Launch"));
    cx.run_until_parked();
    (view, cx)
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

fn find<'a>(tree: &'a Snapshot, role: &str, label: &str) -> Option<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
}

fn states(tree: &Snapshot, role: &str, label: &str) -> Vec<String> {
    find(tree, role, label)
        .unwrap_or_else(|| panic!("{role} \"{label}\" in\n{}", tree.root.outline()))
        .states
        .clone()
}

/// Enter or Space: a row presses on key-up, so send both halves.
fn activate(cx: &mut VisualTestContext, key: &str) {
    cx.simulate_keystrokes(key);
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).expect("a key GPUI knows");
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

#[gpui::test]
fn it_is_a_button_heard_collapsed_then_expanded_with_its_details(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    assert!(states(&tree, "Button", "Details").contains(&"collapsed".to_owned()));
    assert!(
        find(&tree, "Group", "Details").is_none(),
        "no details while shut"
    );

    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    let focus = view.read_with(cx, |b, _| b.focus.clone());
    assert!(
        cx.update(|window, _| focus.is_focused(window)),
        "Tab reaches it"
    );
    activate(cx, "enter");
    assert!(view.read_with(cx, |b, _| b.open));
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    assert!(states(&tree, "Button", "Fewer details").contains(&"expanded".to_owned()));
    assert!(find(&tree, "Group", "Details").is_some(), "the well, named");
    assert!(
        cx.update(|window, _| focus.is_focused(window)),
        "focus stays"
    );

    activate(cx, "space");
    assert!(!view.read_with(cx, |b, _| b.open));
    let tree = snapshot(cx);
    assert!(states(&tree, "Button", "Details").contains(&"collapsed".to_owned()));
    assert!(find(&tree, "Group", "Details").is_none());
}
