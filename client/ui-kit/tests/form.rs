//! K14's form pieces with the rest of the window: a field named by its label and described by
//! its hint and error, the error announced, disabled and read-only fields, a secret's show
//! toggle, a search field's Esc and clear button, a setting row naming its control, and a
//! rules checklist, read from GPUI's accessibility tree.

mod form_support;

use form_support::{
    NAME_HINT, PHOTO_HINT, USER_HINT, below, editor, find, focus, focus_node, focused, open, press,
    snapshot, text,
};
use gpui::{ClipboardItem, TestAppContext, VisualTestContext};

const ERROR: &str = "Usernames have no spaces. Try aiko.tanaka.";

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| cx.read_from_clipboard())
        .and_then(|item| item.text())
}

fn set_clipboard(cx: &mut VisualTestContext, text: &str) {
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned())));
}

#[gpui::test]
fn a_fields_label_names_it_and_its_hint_describes_it(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let tree = snapshot(cx);
    let (_, name) = find(&tree, "TextInput", "Display name").expect("the field, by its label");
    assert_eq!(
        name["aria"]["description"], NAME_HINT,
        "the hint is its description"
    );
    let (_, url) = find(&tree, "TextInput", "Workspace URL").expect("a disabled field");
    assert_eq!(url["aria"]["value"], "kizuna.app/core", "still read out");
}

#[gpui::test]
fn an_error_is_described_and_announced_and_goes_when_fixed(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    let username = cx.update(|_, cx| form.read(cx).username.clone());
    let field = editor(&username, cx);
    cx.update(|_, cx| field.update(cx, |e, cx| e.set_error(Some(ERROR.into()), cx)));
    let tree = snapshot(cx);
    let (_, node) = find(&tree, "TextInput", "Username").expect("the field");
    let description = node["aria"]["description"].as_str().expect("a description");
    assert!(
        description.starts_with(ERROR) && description.contains(USER_HINT),
        "the error first, then the hint: {description}"
    );
    assert!(
        find(&tree, "Alert", ERROR).is_some(),
        "the error line is an alert, so it is announced as it shows"
    );

    cx.update(|_, cx| field.update(cx, |e, cx| e.set_error(None, cx)));
    let tree = snapshot(cx);
    let (_, node) = find(&tree, "TextInput", "Username").expect("the field");
    assert_eq!(
        node["aria"]["description"], USER_HINT,
        "only the hint is left"
    );
    assert!(
        find(&tree, "Alert", ERROR).is_none(),
        "and the alert is gone"
    );
}

#[gpui::test]
fn another_controls_hint_is_read_beside_it(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", "Profile photo").is_some(),
        "the control carries the field's label"
    );
    assert!(
        find(&tree, "Label", PHOTO_HINT).is_some(),
        "its hint is readable text beside it"
    );
}

#[gpui::test]
fn tab_skips_a_disabled_field_and_stops_at_a_read_only_one(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    let (token, workspace, search) = cx.update(|_, cx| {
        let f = form.read(cx);
        (f.token.clone(), f.workspace.clone(), f.search.clone())
    });
    focus(&token, cx);
    cx.simulate_keystrokes("tab");
    let tree_now = snapshot(cx);
    let at = focus_node(&tree_now).expect("focus");
    assert_eq!(at["label"], "Show token", "the show toggle is a Tab stop");
    cx.simulate_keystrokes("tab");
    assert!(focused(&workspace, cx), "a read-only field is a Tab stop");
    cx.simulate_keystrokes("tab");
    assert!(focused(&search, cx), "a disabled field is skipped");
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(&workspace, cx));
}

#[gpui::test]
fn a_read_only_field_copies_but_takes_no_typing(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    let workspace = cx.update(|_, cx| form.read(cx).workspace.clone());
    focus(&workspace, cx);
    set_clipboard(cx, "pasted");
    cx.simulate_input("x");
    cx.simulate_keystrokes("backspace secondary-v secondary-x");
    assert_eq!(
        text(&workspace, cx),
        "kizuna-core",
        "no typing, pasting or cutting"
    );
    cx.simulate_keystrokes("secondary-a secondary-c");
    assert_eq!(
        clipboard(cx).as_deref(),
        Some("kizuna-core"),
        "but it copies"
    );
    let tree = snapshot(cx);
    let (_, node) = find(&tree, "TextInput", "Workspace ID").expect("the field");
    assert_eq!(node["aria"]["value"], "kizuna-core");
}

#[gpui::test]
fn the_show_toggle_reveals_a_secret_but_never_lets_it_copy(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    let token = cx.update(|_, cx| form.read(cx).token.clone());
    focus(&token, cx);
    cx.simulate_input("s3cret");
    assert!(
        !snapshot(cx).to_string().contains("s3cret"),
        "hidden, the secret reaches no one"
    );
    cx.simulate_keystrokes("tab");
    press(cx, "space");
    let field = editor(&token, cx);
    assert!(cx.update(|_, cx| field.read(cx).is_revealed()), "shown");
    let tree_now = snapshot(cx);
    let (_, node) = find(&tree_now, "PasswordInput", "Token").expect("still a password field");
    assert_eq!(
        node["aria"]["value"], "s3cret",
        "shown, it is read out as drawn"
    );
    let toggle = focus_node(&tree_now).expect("focus stays on the toggle");
    assert_eq!(toggle["toggled"], "True", "and the toggle says it is on");

    set_clipboard(cx, "before");
    focus(&token, cx);
    cx.simulate_keystrokes("secondary-a secondary-c secondary-x");
    assert_eq!(
        clipboard(cx).as_deref(),
        Some("before"),
        "shown is not copyable"
    );
    assert_eq!(text(&token, cx), "s3cret");
}

#[gpui::test]
fn esc_clears_a_search_then_goes_on(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    let search = cx.update(|_, cx| form.read(cx).search.clone());
    let dismissed = cx.update(|_, cx| std::rc::Rc::clone(&form.read(cx).dismissed));
    focus(&search, cx);
    cx.simulate_input("aiko");
    cx.simulate_keystrokes("escape");
    assert_eq!(text(&search, cx), "", "the first Esc clears");
    assert_eq!(dismissed.get(), 0, "and goes no further");
    assert!(focused(&search, cx));
    cx.simulate_keystrokes("escape");
    assert_eq!(dismissed.get(), 1, "an empty search lets Esc through");
}

#[gpui::test]
fn a_search_sways_and_says_so_only_once_it_has_waited(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    let search = cx.update(|_, cx| form.read(cx).search.clone());
    let said = std::rc::Rc::new(std::cell::Cell::new(0_usize));
    let send = |cx: &mut VisualTestContext| {
        let said = std::rc::Rc::clone(&said);
        cx.update(|_, cx| {
            search.update(cx, |f, cx| {
                f.search_sent(move |_| said.set(said.get() + 1), cx)
            });
        });
    };
    let swaying = |cx: &mut VisualTestContext| cx.update(|_, cx| search.read(cx).searching(cx));

    // Answered before delay-pending: nothing sways, nothing is said.
    send(cx);
    cx.run_until_parked();
    assert!(!swaying(cx), "a fast search never sways");
    cx.update(|_, cx| search.update(cx, |f, cx| f.search_answered(cx)));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(said.get(), 0, "an answered search says nothing");

    // Still waiting after delay-pending: it sways and "Searching…" is said, once.
    send(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    assert!(swaying(cx), "a slow search sways");
    assert_eq!(said.get(), 1);
    cx.update(|_, cx| search.update(cx, |f, cx| f.search_answered(cx)));
    assert!(!swaying(cx), "the answer stops it");
}

#[gpui::test]
fn the_clear_button_clears_and_gives_focus_back(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    let search = cx.update(|_, cx| form.read(cx).search.clone());
    focus(&search, cx);
    cx.simulate_input("aiko");
    cx.run_until_parked();
    let tree_now = snapshot(cx);
    assert!(
        find(&tree_now, "Button", "Clear search people").is_some(),
        "named after the field"
    );
    let bounds = cx
        .debug_bounds("text-field-button")
        .expect("a clear button over a field with text");
    cx.simulate_click(bounds.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(text(&search, cx), "");
    assert!(focused(&search, cx), "focus is back in the field");
    assert!(
        find(&snapshot(cx), "Button", "Clear search people").is_none(),
        "an empty field has nothing to clear"
    );

    cx.simulate_input("aiko");
    cx.simulate_keystrokes("tab");
    let tree_now = snapshot(cx);
    let at = focus_node(&tree_now).expect("focus");
    assert_eq!(
        at["label"], "Profile photo",
        "the clear button is no Tab stop: Esc does the same"
    );
}

#[gpui::test]
fn a_setting_rows_control_is_reached_and_named_by_the_row(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    let (photo, export) = cx.update(|_, cx| {
        let f = form.read(cx);
        (f.photo.clone(), f.export.clone())
    });
    cx.update(|window, cx| window.focus(&photo, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    assert!(
        cx.update(|window, _| export.is_focused(window)),
        "Tab reaches the row's control"
    );
    let tree = snapshot(cx);
    let (key, row) = find(&tree, "Group", "Export your data").expect("the row, by its name");
    let about = row["aria"]["description"].as_str().expect("its about line");
    assert!(about.starts_with("A copy of your messages"), "{about}");
    assert!(
        below(&tree, key)
            .iter()
            .any(|aria| aria["role"] == "Button" && aria["label"] == "Request export"),
        "the control sits inside the row that names it"
    );
}

#[gpui::test]
fn a_locked_rows_control_cannot_be_changed(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    let (export, change, changed) = cx.update(|_, cx| {
        let f = form.read(cx);
        (
            f.export.clone(),
            f.change.clone(),
            std::rc::Rc::clone(&f.changed),
        )
    });
    let tree_now = snapshot(cx);
    let (_, row) = find(&tree_now, "Group", "Message retention").expect("the locked row");
    assert_eq!(row["aria"]["description"], "Set by your admin.");
    let (_, open) = find(&tree_now, "Button", "Request export").expect("an unlocked control");
    assert_eq!(open["aria"]["on_action"], serde_json::json!(["Focus"]));
    let (_, button) = find(&tree_now, "Button", "Change").expect("its control");
    assert!(
        button["aria"].get("on_action").is_none(),
        "the row disabled it, though the caller did not: {button}"
    );
    cx.update(|window, cx| window.focus(&export, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    assert!(
        !cx.update(|window, _| change.is_focused(window)),
        "Tab passes it by"
    );
    cx.update(|window, cx| window.focus(&change, cx));
    cx.run_until_parked();
    press(cx, "enter");
    assert_eq!(changed.get(), 0, "nothing reaches it");
}

#[gpui::test]
fn rules_say_in_words_which_are_met(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let tree = snapshot(cx);
    let (key, _) = find(&tree, "List", "Username rules").expect("a named list");
    let items: Vec<_> = below(&tree, key)
        .into_iter()
        .filter(|aria| aria["role"] == "ListItem")
        .map(|aria| aria["label"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(
        items,
        ["3 to 20 characters: met", "Starts with a letter: not met"]
    );
}
