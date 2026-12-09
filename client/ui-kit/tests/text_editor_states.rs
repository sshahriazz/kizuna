//! The editor's states with the rest of the window (review of K8a): Tab inside a form and a
//! modal, a field disabled while focused or mid-composition, and what secret fields and
//! screen readers get, read from GPUI's accessibility tree.

mod editor_support;

use std::cell::Cell;
use std::rc::Rc;

use editor_support::form::{focused_field, open_form};
use editor_support::{focus, open, plain, rich};
use gpui::{EntityInputHandler as _, TestAppContext, VisualTestContext};
use kizuna_ui_kit::{TextEditor, TextEditorEvent};
use serde_json::Value;

#[gpui::test]
fn tab_moves_between_fields_and_skips_a_disabled_one(cx: &mut TestAppContext) {
    let (fields, cx) = open_form(cx, false);
    cx.simulate_keystrokes("tab");
    assert_eq!(focused_field(&fields, cx), Some(1), "Tab leaves the field");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(focused_field(&fields, cx), Some(0));
    cx.update(|_, cx| fields[1].update(cx, |v, cx| v.set_disabled(true, cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    assert_eq!(
        focused_field(&fields, cx),
        Some(2),
        "a disabled field without focus is out of the Tab order"
    );
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(focused_field(&fields, cx), Some(0));
    for field in &fields {
        assert_eq!(plain(field, cx), "", "Tab is never typed");
    }
}

#[gpui::test]
fn tab_wraps_inside_a_modal_around_the_fields(cx: &mut TestAppContext) {
    let (fields, cx) = open_form(cx, true);
    focus(&fields[2], cx);
    cx.simulate_keystrokes("tab");
    assert_eq!(
        focused_field(&fields, cx),
        Some(1),
        "Tab on the modal's last field wraps to its first, never behind the dialog"
    );
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(focused_field(&fields, cx), Some(2), "and Shift-Tab back");
    for field in &fields {
        assert_eq!(plain(field, cx), "", "Tab is never typed");
    }
}

#[gpui::test]
fn a_field_disabled_mid_composition_drops_it_and_takes_no_input(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    let changes = Rc::new(Cell::new(0));
    let count = Rc::clone(&changes);
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, e: &TextEditorEvent, _| {
            if *e == TextEditorEvent::Changed {
                count.set(count.get() + 1);
            }
        })
        .detach();
    });
    cx.simulate_input("ab");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "に", None, window, cx);
        });
    });
    let before = changes.get();
    cx.update(|_, cx| view.update(cx, |v, cx| v.set_disabled(true, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(
                v.marked_text_range(window, cx),
                None,
                "the composition is dropped"
            );
            assert!(!v.accepts_text_input(window, cx));
            // What an input method may still send once the form has disabled the field.
            v.unmark_text(window, cx);
            v.set_selected_text_range(0..1, window, cx);
            v.replace_and_mark_text_in_range(None, "ほ", None, window, cx);
            v.replace_text_in_range(None, "!", window, cx);
        });
    });
    assert_eq!(plain(&view, cx), "ab", "nothing is committed later");
    let selection = cx.update(|_, cx| view.read(cx).editor().selection().range());
    assert_eq!(selection, 2..2, "the selection stays");
    assert_eq!(changes.get(), before, "no change is reported");
    cx.update(|_, cx| view.update(cx, |v, cx| v.set_disabled(false, cx)));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| assert!(v.accepts_text_input(window, cx)));
    });
}

/// The accessibility tree's nodes (their `aria` part), with a screen reader connected.
fn screen_reader(cx: &mut VisualTestContext) -> Vec<Value> {
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree: Value = serde_json::from_str(&json).expect("JSON");
    tree["nodes"]
        .as_object()
        .expect("nodes")
        .values()
        .map(|node| node["aria"].clone())
        .collect()
}

/// The node with `role`.
fn node<'a>(nodes: &'a [Value], role: &str) -> Option<&'a Value> {
    nodes.iter().find(|aria| aria["role"] == role)
}

#[gpui::test]
fn secret_fields_hand_their_text_to_no_one(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |cx| TextEditor::secret("Token", cx));
    cx.simulate_input("4071");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let mut adjusted = None;
            let text = v.text_for_range(0..4, &mut adjusted, window, cx);
            assert_eq!(text, None, "not even to the system's Look Up or Services");
        });
    });
    let nodes = screen_reader(cx);
    let field = node(&nodes, "PasswordInput").expect("a password field");
    assert_eq!(field["label"], "Token");
    assert_eq!(field["value"], "••••", "a dot per character");
    let leaked = nodes.iter().any(|aria| aria.to_string().contains("4071"));
    assert!(!leaked, "screen readers never get the digits");
}

#[gpui::test]
fn screen_readers_hear_a_fields_role_name_and_value(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, |cx| TextEditor::single_line("Name", cx));
    cx.simulate_input("Aiko");
    let nodes = screen_reader(cx);
    let field = node(&nodes, "TextInput").expect("a one-line field");
    assert_eq!(field["label"], "Name");
    assert_eq!(field["value"], "Aiko");
    let run = node(&nodes, "TextRun").expect("its text as a run");
    assert_eq!(run["value"], "Aiko");
}

#[gpui::test]
fn screen_readers_hear_a_multi_line_field(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, |cx| TextEditor::multi_line("Notes", cx));
    let nodes = screen_reader(cx);
    let field = node(&nodes, "MultilineTextInput").expect("a multi-line field");
    assert_eq!(field["label"], "Notes");
}
