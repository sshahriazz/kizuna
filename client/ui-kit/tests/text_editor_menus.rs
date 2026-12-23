//! The editor's menus in a headless GPUI window (K8b; v1's menu tests, ported): the `/` list
//! and the `@` picker by keyboard and pointer and as screen readers hear them, the context
//! menu by keyboard and pointer with its disabled items saying why, and an open menu or list
//! holding the page behind it still. The block handle is `text_editor_reorder.rs`'s.

mod editor_support;

use editor_support::menus::{People, key, menu_items, on, options, snapshot};
use editor_support::{MAC, debug, focused, open, open_page, plain, rich, wheel};
use gpui::{App, Modifiers, MouseButton, SharedString, TestAppContext, point, px};
use kizuna_ui_kit::TextEditor;
use kizuna_ui_kit::text_editor::{MentionOption, MentionSource};

fn popup_open(view: &gpui::Entity<TextEditor>, cx: &mut gpui::VisualTestContext) -> bool {
    view.read_with(cx, |v, _| v.popup_open())
}

fn menu_open(view: &gpui::Entity<TextEditor>, cx: &mut gpui::VisualTestContext) -> bool {
    view.read_with(cx, |v, _| v.menu_open())
}

#[gpui::test]
fn the_slash_list_filters_as_you_type_and_turns_the_block(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("/");
    assert!(popup_open(&view, cx));
    assert_eq!(
        options(&view, cx).first().map(String::as_str),
        Some(">Text")
    );
    cx.simulate_input("quo");
    assert_eq!(options(&view, cx), [">Quote"]);
    assert!(focused(&view, cx), "focus never leaves the editor");
    cx.simulate_keystrokes("enter");
    assert_eq!(debug(&view, cx), "hello\n> \n", "the /quo text is gone");
    assert!(!popup_open(&view, cx));
    cx.simulate_input("cited");
    assert_eq!(debug(&view, cx), "hello\n> cited\n");
    // Nothing matches: Enter is a new line again.
    cx.simulate_keystrokes("enter enter");
    cx.simulate_input("/zzz");
    assert!(options(&view, cx).is_empty());
    cx.simulate_keystrokes("enter");
    assert_eq!(debug(&view, cx), "hello\n> cited\n/zzz\n\n");
}

#[gpui::test]
fn the_slash_list_keys_move_pick_and_close(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("/");
    cx.simulate_keystrokes("down down");
    assert_eq!(options(&view, cx)[2], ">Numbered list");
    cx.simulate_keystrokes("up up up");
    assert!(
        options(&view, cx)
            .last()
            .is_some_and(|o| o.starts_with('>')),
        "wraps"
    );
    cx.simulate_keystrokes("escape");
    assert!(!popup_open(&view, cx));
    assert!(focused(&view, cx), "Esc closed the list, not the field");
    cx.simulate_input("x");
    assert!(!popup_open(&view, cx), "stays closed for this /");
    cx.simulate_keystrokes("backspace backspace");
    cx.simulate_input("/b");
    assert_eq!(
        options(&view, cx).first().map(String::as_str),
        Some(">Bulleted list")
    );
    cx.simulate_keystrokes("tab");
    assert_eq!(debug(&view, cx), "- \n", "Tab picks too");
    // A space ends the command.
    cx.simulate_input("/bold now");
    assert!(!popup_open(&view, cx));
}

#[gpui::test]
fn a_pressed_option_runs_and_focus_stays_in_the_editor(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("/quo");
    let row = cx
        .debug_bounds("listbox-active")
        .expect("the option is drawn");
    cx.simulate_click(row.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(debug(&view, cx), "> \n");
    assert!(!popup_open(&view, cx));
    assert!(focused(&view, cx), "the press never took focus");
}

#[gpui::test]
fn the_mention_picker_inserts_a_chip(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |cx| TextEditor::rich("Message", cx).mentions(People));
    cx.simulate_input("hi @ma");
    assert_eq!(options(&view, cx), [">Mateo Silva"]);
    cx.simulate_keystrokes("enter");
    assert_eq!(plain(&view, cx), "hi @Mateo Silva ");
    // From the / list: "Mention someone" types @ and opens the picker.
    cx.simulate_input("/ment");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(options(&view, cx).len(), 3);
    cx.simulate_keystrokes("down enter");
    assert_eq!(plain(&view, cx), "hi @Mateo Silva @Mateo Silva ");
    // Nobody matches: the list says so, and Enter is a new line.
    cx.simulate_input("@zed");
    assert!(popup_open(&view, cx));
    assert!(options(&view, cx).is_empty());
    cx.simulate_keystrokes("enter");
    assert!(!popup_open(&view, cx));
    let text = plain(&view, cx);
    assert!(
        text.ends_with("@zed\n"),
        "a new line, nothing picked: {text:?}"
    );
}

#[gpui::test]
fn the_open_list_is_the_fields_list_box_for_screen_readers(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("/");
    let count = options(&view, cx).len();
    let heard = |cx: &mut gpui::VisualTestContext| {
        let tree = snapshot(cx);
        let field = tree
            .root
            .walk()
            .into_iter()
            .map(|(_, n)| n)
            .find(|n| n.role == "MultilineTextInput" && n.label.as_deref() == Some("Message"))
            .cloned()
            .expect("the field");
        let options: Vec<String> = field
            .children
            .iter()
            .filter(|n| n.role == "ListBoxOption")
            .map(kizuna_ui_kit::a11y::Node::describe)
            .collect();
        (field.states, options)
    };
    let (states, heard_options) = heard(cx);
    assert!(states.iter().any(|s| s == "expanded"), "{states:?}");
    assert_eq!(heard_options.len(), count);
    assert_eq!(
        heard_options.first().map(String::as_str),
        Some(format!("ListBoxOption \"Text\" · selected · 1 of {count}").as_str())
    );
    cx.simulate_keystrokes("down");
    let (_, heard_options) = heard(cx);
    assert_eq!(
        heard_options.get(1).map(String::as_str),
        Some(format!("ListBoxOption \"Bulleted list\" · selected · 2 of {count}").as_str())
    );
    assert!(focused(&view, cx), "focus stays in the field");
    cx.simulate_keystrokes("escape");
    let (states, heard_options) = heard(cx);
    assert!(heard_options.is_empty(), "the options are gone");
    assert!(!states.iter().any(|s| s == "expanded"), "{states:?}");
}

#[gpui::test]
fn the_context_menu_opens_by_keyboard_and_gives_focus_back(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("hello");
    cx.simulate_keystrokes("shift-f10");
    assert!(menu_open(&view, cx));
    assert_eq!(
        menu_items(cx),
        [
            "Cut (Select some text first.)",
            "Copy (Select some text first.)",
            "Paste",
            "Paste as plain text",
            "Select all",
            "Format",
            "Turn into",
            "Block",
        ]
    );
    assert!(!focused(&view, cx), "the menu has focus");
    cx.simulate_keystrokes("escape");
    assert!(!menu_open(&view, cx));
    assert!(focused(&view, cx), "focus is back in the editor");
    // Turn into ▸ Quote, by keyboard only.
    cx.simulate_keystrokes("shift-f10 end up right down down down");
    assert_eq!(on(cx), "MenuItemRadio \"Quote\"");
    key(cx, "enter");
    assert_eq!(debug(&view, cx), "> hello\n");
    assert!(focused(&view, cx));
    // A format from the Format submenu runs on the selection.
    cx.simulate_keystrokes("secondary-a shift-f10 end up up right");
    assert_eq!(on(cx), "MenuItemCheckBox \"Bold\"");
    key(cx, "enter");
    assert_eq!(debug(&view, cx), "> **hello**\n");
    assert!(focused(&view, cx));
}

#[gpui::test]
fn disabled_items_say_why_and_choosing_them_does_nothing(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("hello");
    cx.simulate_keystrokes("shift-f10 home");
    assert_eq!(
        on(cx),
        "MenuItem \"Cut\"",
        "the arrows reach a disabled item"
    );
    key(cx, "enter");
    assert!(menu_open(&view, cx), "choosing it does nothing");
    assert_eq!(plain(&view, cx), "hello");
    cx.simulate_keystrokes("escape");
    // With a selection they can run.
    cx.simulate_keystrokes("secondary-a shift-f10");
    let items = menu_items(cx);
    assert_eq!(items.first().map(String::as_str), Some("Cut"));
    assert_eq!(items.get(1).map(String::as_str), Some("Copy"));
    cx.simulate_keystrokes("escape");
    assert!(focused(&view, cx));
}

#[gpui::test]
fn a_read_only_field_copies_but_never_cuts_or_pastes(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |cx| TextEditor::multi_line("Notes", cx).read_only(true));
    cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.insert_text("fixed"))));
    cx.simulate_keystrokes("secondary-a shift-f10");
    assert!(
        menu_open(&view, cx),
        "a read-only field has its context menu too"
    );
    let items = menu_items(cx);
    assert_eq!(
        items.get(..4),
        Some(
            &[
                "Cut (This text can't be changed.)".to_owned(),
                "Copy".to_owned(),
                "Paste (This text can't be changed.)".to_owned(),
                "Paste as plain text (This text can't be changed.)".to_owned(),
            ][..]
        )
    );
}

#[gpui::test]
fn a_read_only_field_runs_copy_and_select_all_from_its_menu(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |cx| TextEditor::rich("Notes", cx).read_only(true));
    cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.insert_text("fixed"))));
    // Select all, from the menu.
    cx.simulate_keystrokes("shift-f10 end");
    assert_eq!(on(cx), "MenuItem \"Select all\"");
    key(cx, "enter");
    let sel = view.read_with(cx, |v, _| v.editor().selection());
    assert_eq!(sel.range(), 0..5);
    // Copy, from the menu.
    cx.simulate_keystrokes("shift-f10 home down");
    assert_eq!(on(cx), "MenuItem \"Copy\"");
    key(cx, "enter");
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("fixed"));
    assert_eq!(plain(&view, cx), "fixed", "nothing changed");
}

#[gpui::test]
fn the_context_menu_opens_under_the_pointer_where_it_was_pressed(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("hello world");
    let at = view
        .read_with(cx, |v, _| v.caret_bounds(2))
        .expect("laid out")
        .center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    assert!(menu_open(&view, cx));
    let sel = view.read_with(cx, |v, _| v.editor().selection());
    assert_eq!(
        (sel.anchor, sel.head),
        (2, 2),
        "the caret moved where it was pressed"
    );
    let menu = cx.debug_bounds("menu-panel").expect("the menu is drawn");
    assert!(
        (menu.top() - at.y).abs() < px(40.0),
        "it opens at the pointer: {menu:?} vs {at:?}"
    );
    // A press inside the selection keeps it.
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    let sel = view.read_with(cx, |v, _| v.editor().selection());
    assert_eq!(sel.range(), 0..11, "the selection stays for its commands");
    cx.simulate_keystrokes("escape");
    assert!(focused(&view, cx));
    if MAC {
        // Ctrl-click is the right button on macOS, and the menu keeps the focus it takes.
        cx.simulate_click(at, Modifiers::control());
        assert!(menu_open(&view, cx));
        assert!(!focused(&view, cx), "the menu has focus, not the field");
        cx.simulate_keystrokes("escape");
        assert!(!menu_open(&view, cx), "Esc reaches the menu");
        assert!(focused(&view, cx));
    }
}

#[gpui::test]
fn an_open_menu_stays_put_and_holds_the_page_still(cx: &mut TestAppContext) {
    let (page, view, cx) = open_page(cx, 600.0);
    cx.simulate_input("hello world");
    let text_at = view
        .read_with(cx, |v, _| v.caret_bounds(2))
        .expect("laid out")
        .center();
    // Without a menu the page scrolls (so the counter below means something).
    wheel(cx, point(px(400.0), px(500.0)), -10.0);
    assert_eq!(page.read_with(cx, |p, _| p.seen.get()), 1);
    page.update(cx, |p, _| {
        p.seen.set(0);
        p.scroll.set_offset(point(px(0.0), px(0.0)));
    });
    cx.run_until_parked();
    cx.simulate_mouse_down(text_at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(text_at, MouseButton::Right, Modifiers::none());
    assert!(menu_open(&view, cx));
    assert!(
        !focused(&view, cx),
        "the menu keeps focus after a right-click"
    );
    cx.simulate_keystrokes("down down");
    assert_eq!(
        debug(&view, cx),
        "hello world\n",
        "arrows move in the menu, not the text"
    );
    let menu = cx.debug_bounds("menu-panel").expect("the menu is drawn");
    for at in [menu.center(), point(px(400.0), px(500.0))] {
        wheel(cx, at, -200.0);
    }
    assert_eq!(
        page.read_with(cx, |p, _| p.seen.get()),
        0,
        "nothing reached the page"
    );
    assert_eq!(page.read_with(cx, |p, _| p.scroll.offset()).y, px(0.0));
    assert_eq!(
        cx.debug_bounds("menu-panel"),
        Some(menu),
        "the menu did not move"
    );
    // The text behind it is not hovered through it.
    cx.simulate_mouse_move(text_at, None, Modifiers::none());
    assert!(view.read_with(cx, |v, _| v.handle_line().is_none()));
    // A press outside closes it without touching the text.
    let before = view.read_with(cx, |v, _| v.editor().selection());
    let outside = point(px(700.0), px(560.0));
    cx.simulate_mouse_down(outside, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
    assert!(!menu_open(&view, cx));
    assert_eq!(view.read_with(cx, |v, _| v.editor().selection()), before);
    assert!(focused(&view, cx));
}

#[gpui::test]
fn the_slash_list_holds_the_pointer_and_the_page_still(cx: &mut TestAppContext) {
    let (page, view, cx) = open_page(cx, 500.0);
    for _ in 0..8 {
        cx.simulate_input("a line");
        cx.simulate_keystrokes("shift-enter");
    }
    cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |e| e.move_to(0, false))));
    cx.run_until_parked();
    let line_two = view
        .read_with(cx, |v, _| v.caret_bounds(14))
        .expect("laid out")
        .center();
    cx.simulate_mouse_move(line_two, None, Modifiers::none());
    assert!(
        view.read_with(cx, |v, _| v.handle_line().is_some()),
        "hover works"
    );
    cx.simulate_mouse_move(point(px(700.0), px(20.0)), None, Modifiers::none());
    cx.simulate_input("/");
    assert!(popup_open(&view, cx));
    let popup = cx.debug_bounds("listbox-popup").expect("the list is drawn");
    assert!(popup.contains(&line_two), "the list covers line two");
    cx.simulate_mouse_move(line_two, None, Modifiers::none());
    assert!(
        view.read_with(cx, |v, _| v.handle_line().is_none()),
        "no hover behind it"
    );
    // Scrolling over the list, the text or the page moves only the list.
    let before = page.read_with(cx, |p, _| p.scroll.offset());
    for at in [popup.center(), point(px(700.0), px(450.0))] {
        wheel(cx, at, -60.0);
    }
    assert_eq!(
        page.read_with(cx, |p, _| p.scroll.offset()),
        before,
        "the page is still"
    );
    assert_eq!(
        page.read_with(cx, |p, _| p.seen.get()),
        0,
        "nothing reached it"
    );
    // ↑ ↓ keep the highlighted option in view, past every group heading.
    let count = options(&view, cx).len();
    for step in 0..count + 2 {
        cx.simulate_keystrokes(if step == 0 { "up" } else { "down" });
        let popup = cx.debug_bounds("listbox-popup").expect("the list is drawn");
        let row = cx
            .debug_bounds("listbox-active")
            .expect("the highlighted row");
        assert!(
            row.top() >= popup.top() - px(0.5) && row.bottom() <= popup.bottom() + px(0.5),
            "step {step}: {row:?} outside {popup:?}"
        );
    }
    assert!(popup_open(&view, cx));
    // Focus leaving the field closes it.
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert!(!popup_open(&view, cx));
}

/// Finds no one, and says so at length.
struct NoOne;

impl MentionSource for NoOne {
    fn search(&self, _: &str, _: &App) -> Vec<MentionOption> {
        Vec::new()
    }

    fn nothing(&self, _: &str, _: &App) -> Option<SharedString> {
        let words = "No one seen here matches. You're offline, so the rest of the workspace can't \
                     be searched until you're back.";
        Some(words.into())
    }
}

#[gpui::test]
fn what_an_empty_list_says_wraps_inside_it(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, |cx| TextEditor::rich("Message", cx).mentions(NoOne));
    cx.simulate_input("hi @zed");
    cx.run_until_parked();
    let line = cx.debug_bounds("menu-empty").expect("drawn");
    let text = cx.debug_bounds("menu-empty-words").expect("drawn");
    assert!(
        text.right() <= line.right(),
        "cut off: {text:?} in {line:?}"
    );
    assert!(text.size.height > px(30.0), "on several lines: {text:?}");
}
