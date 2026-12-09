//! The accessibility inspector (docs/04 §11.4 item 3) in a headless window with a screen
//! reader connected: ⌘⌥I opens it as a named pane with focus on its first control; it shows
//! the window's tree without itself, with the same problems the window has; ⌘⌥I again closes it
//! and gives focus back to the page.

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_ui_gallery::Inspector;
use kizuna_ui_gallery::inspector::LANDMARK;
use kizuna_ui_kit::a11y::Node;

const KEY: &str = if cfg!(target_os = "macos") {
    "cmd-alt-i"
} else {
    "ctrl-alt-i"
};

fn is_inspector(node: &Node) -> bool {
    node.role == "Complementary" && node.label.as_deref() == Some(LANDMARK)
}

/// A few frames.
fn settle(vcx: &mut VisualTestContext) {
    for _ in 0..3 {
        vcx.update(|window, _| window.refresh());
        vcx.run_until_parked();
    }
}

/// The inspector reads the last frame's tree, as it does after every frame in a real window
/// (a headless window runs no frame callbacks).
fn read(inspector: &Entity<Inspector>, vcx: &mut VisualTestContext) {
    vcx.update(|window, cx| inspector.update(cx, |i, cx| i.read_tree(window, cx)));
    vcx.run_until_parked();
}

#[gpui::test]
fn the_inspector_opens_by_keyboard_and_is_a_pane(cx: &mut TestAppContext) {
    let (gallery, vcx) = support::open(cx);
    let page = vcx.update(|window, cx| window.focused(cx));
    assert!(page.is_some(), "the first page has focus");

    vcx.simulate_keystrokes(KEY);
    settle(vcx);
    let inspector = vcx
        .update(|_, cx| gallery.read(cx).inspector().cloned())
        .expect("the key opens the inspector");
    let first = vcx.update(|window, cx| {
        inspector
            .read(cx)
            .first_focus()
            .is_some_and(|focus| focus.is_focused(window))
    });
    assert!(first, "its first control has focus");

    let window_tree = support::snapshot(vcx);
    let panes = window_tree
        .root
        .walk()
        .into_iter()
        .filter(|(_, node)| is_inspector(node))
        .count();
    assert_eq!(panes, 1, "a Complementary pane named {LANDMARK:?}");

    settle(vcx);
    read(&inspector, vcx);
    let (shown, problems) = vcx.update(|_, cx| {
        let inspector = inspector.read(cx);
        (inspector.tree().cloned(), inspector.problems().to_vec())
    });
    let shown = shown.expect("it shows the tree");
    let nodes = shown.root.walk();
    assert!(
        nodes.iter().all(|(_, node)| !is_inspector(node)),
        "it leaves itself out"
    );
    assert!(
        nodes
            .iter()
            .any(|(_, node)| node.role == "Navigation" && node.label.as_deref() == Some("Pages")),
        "it shows the window's tree"
    );
    let window_tree = support::snapshot(vcx);
    assert_eq!(
        problems,
        window_tree.without(is_inspector).problems(),
        "it lists the window's problems"
    );

    vcx.simulate_keystrokes(KEY);
    settle(vcx);
    assert!(
        vcx.update(|_, cx| gallery.read(cx).inspector().is_none()),
        "the key closes it"
    );
    assert_eq!(
        vcx.update(|window, cx| window.focused(cx)),
        page,
        "focus goes back to the page"
    );
}
