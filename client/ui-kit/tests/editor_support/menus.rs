//! Helpers for the editor's menus, lists, toolbar and link dialog (K8b): a people source for
//! the `@` picker, keys pressed and let go, frames, and what a screen reader hears.

use std::time::Duration;

use gpui::{App, Entity, KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use kizuna_rich_text::Mention;
use kizuna_ui_kit::TextEditor;
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::text_editor::{MentionOption, MentionSource};
use kizuna_ui_kit::theme::Preferences;
use serde_json::Value;

/// Three people, found by a piece of their name.
pub struct People;

impl MentionSource for People {
    fn search(&self, query: &str, _: &App) -> Vec<MentionOption> {
        [
            ("u1", "Mei Chen", "@mei"),
            ("u2", "Mateo Silva", "@mateo"),
            ("u3", "Aiko Tanaka", "@aiko"),
        ]
        .into_iter()
        .filter(|(_, name, _)| name.to_lowercase().contains(&query.to_lowercase()))
        .map(|(id, name, handle)| MentionOption {
            mention: Mention::user(id, name),
            detail: Some(handle.into()),
        })
        .collect()
    }
}

/// The open list's options, the highlighted one marked `>`.
pub fn options(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |v, _| v.popup_options())
}

/// Selects `anchor..head` in the editor.
pub fn select(view: &Entity<TextEditor>, cx: &mut VisualTestContext, anchor: usize, head: usize) {
    cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.select(anchor, head))));
    cx.run_until_parked();
}

/// A key pressed and let go: menu items and buttons act on key up.
pub fn key(cx: &mut VisualTestContext, key: &str) {
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os)
        .unwrap_or_else(|e| panic!("{key}: {e}"))
        .with_simulated_ime();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.run_until_parked();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// One frame `ms` after the last.
pub fn frame(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

/// Frames until every entrance and exit has ended.
pub fn settle(cx: &mut VisualTestContext) {
    for _ in 0..10 {
        frame(cx, 200);
    }
}

/// Opens `make` alone in a window with reduce motion on or off, focused.
pub fn open_reduced(
    cx: &mut TestAppContext,
    reduced: bool,
    make: fn(&mut gpui::Context<TextEditor>) -> TextEditor,
) -> (Entity<TextEditor>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(Preferences::default(), cx);
        kizuna_ui_kit::a11y::set_reduce_motion(reduced, cx);
    });
    let (view, cx) = cx.add_window_view(|_, cx| make(cx));
    super::focus(&view, cx);
    (view, cx)
}

/// The tree as GPUI dumps it (with descriptions, which the kit's `Snapshot` leaves out).
pub fn tree(cx: &mut VisualTestContext) -> Value {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    serde_json::from_str(&json).expect("JSON")
}

/// The tree as the kit reads it (roles, names, states).
pub fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    let json = tree(cx).to_string();
    Snapshot::parse(&json).expect("a tree")
}

/// Every node's `aria`, in reading order.
pub fn read(tree: &Value) -> Vec<&Value> {
    fn walk<'a>(nodes: &'a Value, at: &str, out: &mut Vec<&'a Value>) {
        out.push(&nodes[at]["aria"]);
        for child in nodes[at]["children"].as_array().into_iter().flatten() {
            if let Some(child) = child.as_str() {
                walk(nodes, child, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(root) = tree["root"].as_str() {
        walk(&tree["nodes"], root, &mut out);
    }
    out
}

/// The open menu's items as heard: the name, and why it can't be chosen if it can't.
pub fn menu_items(cx: &mut VisualTestContext) -> Vec<String> {
    let tree = tree(cx);
    read(&tree)
        .into_iter()
        .filter(|aria| {
            aria["role"]
                .as_str()
                .is_some_and(|r| r.starts_with("MenuItem"))
        })
        .map(|aria| {
            let label = aria["label"].as_str().unwrap_or_default();
            match aria["description"].as_str() {
                Some(why) => format!("{label} ({why})"),
                None => label.to_owned(),
            }
        })
        .collect()
}

/// What holds focus, as a screen reader hears it: `MenuItem "Copy"`.
pub fn on(cx: &mut VisualTestContext) -> String {
    let tree = snapshot(cx);
    tree.root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .find(|n| n.focused)
        .map_or_else(
            || "nothing".to_owned(),
            |n| format!("{} \"{}\"", n.role, n.label.as_deref().unwrap_or_default()),
        )
}
