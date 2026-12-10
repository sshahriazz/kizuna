//! A form in a headless window for K14's tests: form fields around text fields (named, with a
//! hint; in error; a secret; read-only; disabled; a search), another control with its hint, a
//! setting row in a panel and a rules checklist. Tab moves focus (`focus::window_keys`); Esc
//! that nothing inside takes is counted, as the overlay around a search field would take it.

#![allow(dead_code)]

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, KeyUpEvent, Keystroke, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::focus::window_keys;
use kizuna_ui_kit::form::{FormField, TextField, Trailing, form_field, rules, setting_row};
use kizuna_ui_kit::theme::Preferences;
use kizuna_ui_kit::traits::Clickable as _;
use kizuna_ui_kit::{Dismiss, TextEditor};
use serde_json::Value;

pub const NAME_HINT: &str = "Shown next to your messages.";
pub const USER_HINT: &str = "3 to 20 characters.";
pub const PHOTO_HINT: &str = "PNG or JPEG, up to 5 MB.";

pub struct Form {
    pub name: Entity<TextField>,
    pub username: Entity<TextField>,
    pub token: Entity<TextField>,
    pub workspace: Entity<TextField>,
    pub url: Entity<TextField>,
    pub search: Entity<TextField>,
    pub photo: FocusHandle,
    pub export: FocusHandle,
    /// The locked row's button.
    pub change: FocusHandle,
    /// Clicks that reached the locked row's button.
    pub changed: Rc<Cell<usize>>,
    /// Esc that reached the window.
    pub dismissed: Rc<Cell<usize>>,
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let dismissed = Rc::clone(&self.dismissed);
        let row = setting_row("export", "Export your data")
            .about("A copy of your messages and files, by email.")
            .control(button("export-data", "Request export").focusable(&self.export));
        let changed = Rc::clone(&self.changed);
        let locked = setting_row("retention", "Message retention")
            .locked(true)
            .control(
                button("change", "Change")
                    .focusable(&self.change)
                    .on_click(move |_, _, _| changed.set(changed.get() + 1)),
            );
        window_keys(
            div()
                .size_full()
                .flex()
                .flex_col()
                .on_action(move |_: &Dismiss, _, _| dismissed.set(dismissed.get() + 1))
                .child(FormField::text("f-name", &self.name))
                .child(FormField::text("f-user", &self.username))
                .child(FormField::text("f-token", &self.token))
                .child(FormField::text("f-workspace", &self.workspace))
                .child(FormField::text("f-url", &self.url))
                .child(FormField::text("f-search", &self.search))
                .child(
                    form_field("f-photo", "Profile photo")
                        .control(button("photo", "Profile photo").focusable(&self.photo))
                        .hint(PHOTO_HINT),
                )
                .child(panel().rows().child(row).child(locked))
                .child(
                    rules("rules", "Username rules")
                        .rule("3 to 20 characters", true)
                        .rule("Starts with a letter", false),
                ),
        )
    }
}

/// A one-line field named `label` holding `text`, built further by `then`.
fn field(
    cx: &mut Context<Form>,
    label: &'static str,
    text: &'static str,
    then: fn(TextEditor) -> TextEditor,
) -> Entity<TextField> {
    cx.new(|cx| {
        TextField::new(Trailing::None, cx, |cx| {
            let mut editor = then(TextEditor::single_line(label, cx));
            editor.update_editor(cx, |e| e.insert_text(text));
            editor
        })
    })
}

/// Opens the form, a screen reader connected, with nothing focused.
pub fn open(cx: &mut TestAppContext) -> (Entity<Form>, &mut VisualTestContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (form, cx) = cx.add_window_view(|_, cx| Form {
        name: field(cx, "Display name", "", |e| e.hint(NAME_HINT)),
        username: field(cx, "Username", "aiko tanaka", |e| e.hint(USER_HINT)),
        token: cx.new(|cx| TextField::secret("Token", cx)),
        workspace: field(cx, "Workspace ID", "kizuna-core", |e| e.read_only(true)),
        url: field(cx, "Workspace URL", "kizuna.app/core", |e| e.disabled(true)),
        search: cx.new(|cx| TextField::search("Search people", cx)),
        photo: cx.focus_handle().tab_stop(true),
        export: cx.focus_handle().tab_stop(true),
        change: cx.focus_handle().tab_stop(true),
        changed: Rc::default(),
        dismissed: Rc::default(),
    });
    cx.simulate_resize(size(px(900.), px(1400.)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    (form, cx)
}

/// The editor of `field`.
pub fn editor(field: &Entity<TextField>, cx: &mut VisualTestContext) -> Entity<TextEditor> {
    cx.update(|_, cx| field.read(cx).editor().clone())
}

/// Focuses `field`'s editor.
pub fn focus(field: &Entity<TextField>, cx: &mut VisualTestContext) {
    let editor = editor(field, cx);
    cx.update(|window, cx| {
        let handle = editor.read(cx).focus_handle().clone();
        window.focus(&handle, cx);
    });
    cx.run_until_parked();
}

/// Whether `field`'s editor has focus.
pub fn focused(field: &Entity<TextField>, cx: &mut VisualTestContext) -> bool {
    let editor = editor(field, cx);
    cx.update(|window, cx| editor.read(cx).focus_handle().is_focused(window))
}

/// The text `field` holds.
pub fn text(field: &Entity<TextField>, cx: &mut VisualTestContext) -> String {
    let editor = editor(field, cx);
    cx.update(|_, cx| editor.read(cx).editor().plain_text())
}

/// The accessibility tree as GPUI dumps it (it carries descriptions, which the kit's
/// `Snapshot` leaves out).
pub fn snapshot(cx: &mut VisualTestContext) -> Value {
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    serde_json::from_str(&json).expect("JSON")
}

/// The key and node of the first node with `role` and `label`.
pub fn find<'a>(tree: &'a Value, role: &str, label: &str) -> Option<(&'a String, &'a Value)> {
    tree["nodes"]
        .as_object()?
        .iter()
        .find(|(_, node)| node["aria"]["role"] == role && node["aria"]["label"] == label)
}

/// Every node with `label`, whatever its role.
pub fn labelled<'a>(tree: &'a Value, label: &str) -> Vec<&'a Value> {
    tree["nodes"]
        .as_object()
        .map(|nodes| {
            nodes
                .values()
                .filter(|node| node["aria"]["label"] == label)
                .collect()
        })
        .unwrap_or_default()
}

/// The `aria` part of every node under `key`, in reading order.
pub fn below<'a>(tree: &'a Value, key: &str) -> Vec<&'a Value> {
    fn walk<'a>(nodes: &'a Value, at: &str, out: &mut Vec<&'a Value>) {
        for child in nodes[at]["children"].as_array().into_iter().flatten() {
            if let Some(child) = child.as_str() {
                out.push(&nodes[child]["aria"]);
                walk(nodes, child, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(&tree["nodes"], key, &mut out);
    out
}

/// The `aria` part of the node holding keyboard focus.
pub fn focus_node(tree: &Value) -> Option<&Value> {
    let key = tree["gpui_focus"].as_str()?;
    Some(&tree["nodes"][key]["aria"])
}

/// `key` pressed and let go, as a keyboard does (a press acts on the key-up).
pub fn press(cx: &mut VisualTestContext, key: &str) {
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).unwrap_or_else(|e| panic!("{key}: {e}"));
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}
