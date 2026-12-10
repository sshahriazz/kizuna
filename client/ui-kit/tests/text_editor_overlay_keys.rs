//! What the frame around the field is for (K8b): an overlay drawn beside the field, not in
//! it, keeps the keys it doesn't use from the editor behind it. With the context menu or the
//! selection toolbar focused, Backspace and ⌘B leave the text as it is, and Tab in the toolbar
//! moves focus on rather than indenting a list item. The toolbar's link tool opens a dialog
//! and is no toggle.

mod editor_support;

use editor_support::menus::{on, select, snapshot};
use editor_support::{debug, focused, open, rich};
use gpui::{TestAppContext, VisualTestContext};
use kizuna_ui_kit::TextEditor;

fn menu_open(view: &gpui::Entity<TextEditor>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |v, _| v.menu_open())
}

#[gpui::test]
fn keys_in_the_context_menu_never_reach_the_editor(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("keep this");
    cx.simulate_keystrokes("secondary-a shift-f10");
    assert!(menu_open(&view, cx));
    assert!(!focused(&view, cx));
    cx.simulate_keystrokes("backspace secondary-b");
    assert_eq!(debug(&view, cx), "keep this\n", "nothing deleted or bolded");
    cx.simulate_keystrokes("escape");
    assert!(focused(&view, cx));
    let sel = view.read_with(cx, |v, _| v.editor().selection());
    assert_eq!(sel.range(), 0..9, "the selection is as it was");
}

#[gpui::test]
fn keys_in_the_toolbar_never_reach_the_editor(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("keep this");
    select(&view, cx, 0, 4);
    cx.simulate_keystrokes("alt-f10");
    assert_eq!(on(cx), "Button \"Bold\"");
    cx.simulate_keystrokes("backspace secondary-b");
    assert_eq!(debug(&view, cx), "keep this\n", "nothing deleted or bolded");
}

#[gpui::test]
fn tab_in_the_toolbar_moves_on_and_never_indents(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("- item");
    assert_eq!(debug(&view, cx), "- item\n");
    select(&view, cx, 0, 4);
    cx.simulate_keystrokes("alt-f10");
    assert_eq!(on(cx), "Button \"Bold\"");
    cx.simulate_keystrokes("tab");
    assert_eq!(
        debug(&view, cx),
        "- item\n",
        "the list item is not indented"
    );
    assert_ne!(on(cx), "Button \"Italic\"", "Tab leaves the toolbar");
}

#[gpui::test]
fn the_link_tool_is_no_toggle(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("see docs");
    select(&view, cx, 4, 8);
    cx.simulate_keystrokes("secondary-shift-u");
    cx.simulate_input("kizuna.app");
    cx.simulate_keystrokes("enter");
    select(&view, cx, 4, 8);
    assert!(view.read_with(cx, |v, cx| v.toolbar_shown(cx)));
    let tree = snapshot(cx);
    let link = tree
        .root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .find(|n| n.role == "Button" && n.label.as_deref() == Some("Link"))
        .map(kizuna_ui_kit::a11y::Node::describe)
        .expect("the link tool");
    assert!(
        !link.contains("toggled"),
        "on a link, still no toggle: {link}"
    );
}
