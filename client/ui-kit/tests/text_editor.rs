//! The text editor in a headless GPUI window (moved from v1's editor tests): typing and the
//! markdown input rules, the shortcuts, the clipboard, secret and single-line fields, Tab,
//! input methods, what screen readers read, and the command registry.

mod editor_support;

use std::cell::RefCell;
use std::rc::Rc;

use editor_support::{MAC, debug, focus, focused, open, plain, rich};
use gpui::{ClipboardItem, EntityInputHandler as _, TestAppContext};
use kizuna_rich_text::{Clip, Mention};
use kizuna_ui_kit::text_editor::commands::{self, Command};
use kizuna_ui_kit::{TextEditor, TextEditorEvent, clipboard};

#[gpui::test]
fn typing_turns_markdown_into_formatting(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("Ship **it** today");
    assert_eq!(debug(&view, cx), "Ship **it** today\n");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("- milk");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("eggs");
    cx.simulate_keystrokes("tab");
    assert_eq!(debug(&view, cx), "Ship **it** today\n- milk\n  - eggs\n");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(debug(&view, cx), "Ship **it** today\n- milk\n- eggs\n");
}

#[gpui::test]
fn shortcuts_format_the_selection(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("hello world");
    cx.simulate_keystrokes(if MAC {
        "alt-shift-left"
    } else {
        "ctrl-shift-left"
    });
    cx.simulate_keystrokes("secondary-b secondary-i");
    assert_eq!(debug(&view, cx), "hello _**world**_\n");
    cx.simulate_keystrokes("secondary-shift-8");
    assert_eq!(debug(&view, cx), "- hello _**world**_\n");
}

#[gpui::test]
fn copy_and_paste_keep_formatting_and_plain_paste_drops_it(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("**bold** and `code`");
    cx.simulate_keystrokes("secondary-a secondary-c");
    let copied = cx.update(|_, cx| cx.read_from_clipboard()).expect("copied");
    assert_eq!(copied.text().as_deref(), Some("bold and code"));
    cx.simulate_keystrokes("right enter secondary-v");
    assert_eq!(
        debug(&view, cx),
        "**bold** and `code`\n**bold** and `code`\n"
    );
    cx.simulate_keystrokes("enter secondary-shift-v");
    assert_eq!(
        debug(&view, cx),
        "**bold** and `code`\n**bold** and `code`\nbold and code\n"
    );
}

#[gpui::test]
fn secret_fields_hide_their_text_and_never_copy_it(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |cx| TextEditor::secret("Token", cx));
    cx.simulate_input("4071");
    assert_eq!(plain(&view, cx), "4071");
    cx.simulate_keystrokes("left backspace");
    assert_eq!(
        plain(&view, cx),
        "401",
        "the caret steps over one hidden digit at a time"
    );
    let read = cx.update(|_, cx| view.read(cx).accessible_text());
    assert_eq!(read.runs, ["•••"], "screen readers never get the digits");
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("before".into())));
    cx.simulate_keystrokes("secondary-a secondary-c secondary-x");
    let clip = cx
        .update(|_, cx| cx.read_from_clipboard())
        .expect("clipboard");
    assert_eq!(clip.text().as_deref(), Some("before"), "not copied");
    assert_eq!(plain(&view, cx), "401", "not cut");
}

#[gpui::test]
fn markdown_text_from_other_apps_pastes_formatted(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("- one\n- **two**".into()));
    });
    cx.simulate_keystrokes("secondary-v");
    assert_eq!(debug(&view, cx), "- one\n- **two**\n");
}

#[gpui::test]
fn enter_submits_single_line_fields(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |cx| TextEditor::single_line("Search", cx));
    let submitted = Rc::new(RefCell::new(0));
    let count = Rc::clone(&submitted);
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, e: &TextEditorEvent, _| {
            if *e == TextEditorEvent::Submit {
                *count.borrow_mut() += 1;
            }
        })
        .detach();
    });
    cx.simulate_input("find me");
    cx.simulate_keystrokes("enter");
    assert_eq!(*submitted.borrow(), 1);
    assert_eq!(debug(&view, cx), "find me\n");
    // Pasted lines join into one.
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("a\nb".into())));
    cx.simulate_keystrokes("secondary-v");
    assert_eq!(debug(&view, cx), "find mea b\n");
}

#[gpui::test]
fn tab_nests_list_items_and_is_never_typed(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    // Outside a list Tab goes on to the window (which moves focus) and types nothing.
    cx.simulate_input("plain");
    cx.simulate_keystrokes("tab");
    assert_eq!(debug(&view, cx), "plain\n");
    focus(&view, cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("- a");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("b");
    cx.simulate_keystrokes("tab");
    assert_eq!(debug(&view, cx), "plain\n- a\n  - b\n");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(debug(&view, cx), "plain\n- a\n- b\n");
}

#[gpui::test]
fn input_methods_compose_outside_the_document(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("a🙂");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "に", Some(1..1), window, cx);
            assert_eq!(v.editor().plain_text(), "a🙂");
            assert_eq!(v.marked_text_range(window, cx), Some(3..4));
            assert_eq!(v.text_length_utf16(window, cx), Some(4));
            v.replace_and_mark_text_in_range(None, "にほ", Some(2..2), window, cx);
            v.replace_text_in_range(None, "日本", window, cx);
            assert_eq!(v.editor().plain_text(), "a🙂日本");
            assert_eq!(v.marked_text_range(window, cx), None);
            let sel = v.selected_text_range(false, window, cx).expect("selection");
            assert_eq!(sel.range, 5..5);
        });
    });
}

#[gpui::test]
fn input_methods_find_the_text_where_it_is_drawn(cx: &mut TestAppContext) {
    // A single-line field scrolled sideways: the boxes are the element's origin plus the
    // text's place, less the scroll.
    let (view, cx) = open(cx, |cx| TextEditor::single_line("Name", cx));
    let typed = "word ".repeat(200);
    cx.simulate_input(&typed);
    let end = typed.len();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "にほ", Some(2..2), window, cx);
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let element = v.text_bounds().expect("drawn");
            let start = v
                .bounds_for_range(end..end, element, window, cx)
                .expect("the composition's start");
            let after = v
                .bounds_for_range(end + 2..end + 2, element, window, cx)
                .expect("its end");
            assert_eq!(
                start.top(),
                element.top(),
                "one line, not scrolled up or down"
            );
            assert!(
                after.left() > start.left(),
                "the candidate window follows it"
            );
            assert!(
                start.left() >= element.left() && after.left() <= element.right(),
                "the composition is in view: {start:?} {after:?} in {element:?}"
            );
            let first = v
                .bounds_for_range(0..0, element, window, cx)
                .expect("the first character");
            assert!(
                first.left() < element.left(),
                "the start scrolled out of view"
            );
            assert_eq!(Some(first.origin), v.caret_bounds(0).map(|b| b.origin));
            let index = v.character_index_for_point(after.origin, window, cx);
            assert!(index.is_some(), "a point on the text has an index");
        });
    });
}

#[gpui::test]
fn input_methods_get_one_box_per_line_of_a_selection(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |cx| TextEditor::multi_line("Notes", cx));
    cx.simulate_input("one");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("two");
    cx.run_until_parked();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let element = v.text_bounds().expect("drawn");
            let word = v.selection_bounds_for_range(0..3, element, window, cx);
            assert_eq!(word.len(), 1, "one line, one box");
            assert_eq!(word[0].origin, element.origin, "from the element's corner");
            assert!(word[0].size.width > gpui::px(0.0));
            let both = v.selection_bounds_for_range(0..7, element, window, cx);
            assert_eq!(both.len(), 2, "two lines, two boxes");
            assert!(both[1].top() > both[0].top());
            assert!(
                both.iter().all(|b| element.contains(&b.origin)),
                "inside the field: {both:?} in {element:?}"
            );
        });
    });
}

#[gpui::test]
fn mentions_read_as_their_label(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.update_editor(cx, |e| {
                e.insert_text("hi ");
                e.insert_mention(&Mention::user("1", "Mei"));
            });
            let read = v.accessible_text();
            assert_eq!(read.runs, ["hi @Mei "]);
            assert_eq!(read.focus, (0, 8));
        });
    });
}

#[gpui::test]
fn blocks_move_and_duplicate_by_keyboard(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("one");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("- two");
    cx.simulate_keystrokes("alt-shift-up");
    assert_eq!(debug(&view, cx), "- two\none\n");
    cx.simulate_keystrokes("alt-shift-down");
    assert_eq!(debug(&view, cx), "one\n- two\n");
    cx.simulate_keystrokes("secondary-d");
    assert_eq!(debug(&view, cx), "one\n- two\n- two\n");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(debug(&view, cx), "one\n- two\n");
    // Without people to offer, @ is just a character.
    cx.simulate_input(" @me");
    assert_eq!(debug(&view, cx), "one\n- two @me\n");
}

#[gpui::test]
fn disabled_fields_ignore_typing_and_keep_their_place(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |cx| TextEditor::single_line("Name", cx));
    cx.simulate_input("Aiko");
    cx.update(|_, cx| view.update(cx, |v, cx| v.set_disabled(true, cx)));
    cx.run_until_parked();
    assert!(focused(&view, cx), "focus stays, so Tab goes on from here");
    cx.simulate_input("x");
    cx.simulate_keystrokes("backspace");
    assert_eq!(plain(&view, cx), "Aiko", "typing does nothing");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.replace_text_in_range(None, "!", window, cx));
    });
    assert_eq!(plain(&view, cx), "Aiko", "not editable");
    cx.update(|_, cx| view.update(cx, |v, cx| v.set_disabled(false, cx)));
    focus(&view, cx);
    cx.simulate_input("!");
    assert_eq!(plain(&view, cx), "Aiko!");
}

#[gpui::test]
fn commands_run_by_id_and_rich_ones_skip_plain_fields(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_input("hello");
    cx.simulate_keystrokes("secondary-a");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.run_command(commands::id::BOLD, window, cx));
    });
    assert_eq!(debug(&view, cx), "**hello**\n");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.run_command(commands::id::QUOTE, window, cx));
    });
    assert_eq!(debug(&view, cx), "> **hello**\n");
    // An app's own command, by id.
    cx.update(|_, cx| {
        commands::register(
            Command::custom("app.sign", "Sign", "✍", |e| e.insert_text(" — Aiko")),
            cx,
        );
    });
    cx.simulate_keystrokes("right");
    cx.update(|window, cx| view.update(cx, |v, cx| v.run_command("app.sign", window, cx)));
    assert_eq!(plain(&view, cx), "hello — Aiko");
}

#[gpui::test]
fn rich_commands_do_nothing_in_plain_fields(cx: &mut TestAppContext) {
    let (field, cx) = open(cx, |cx| TextEditor::single_line("Name", cx));
    cx.simulate_input("plain");
    cx.simulate_keystrokes("secondary-a");
    cx.update(|window, cx| {
        field.update(cx, |v, cx| v.run_command(commands::id::BOLD, window, cx));
    });
    assert_eq!(debug(&field, cx), "plain\n", "no formats in a plain field");
    cx.update(|window, cx| {
        field.update(cx, |v, cx| v.run_command(commands::id::CUT, window, cx));
    });
    cx.run_until_parked();
    assert_eq!(
        plain(&field, cx),
        "",
        "the clipboard's commands work everywhere"
    );
}

#[gpui::test]
fn an_installed_clipboard_backend_carries_every_copy_and_paste(cx: &mut TestAppContext) {
    struct Board(Rc<RefCell<Clip>>);
    impl clipboard::Backend for Board {
        fn read(&self, _: &mut gpui::App) -> Clip {
            self.0.borrow().clone()
        }
        fn write(&self, clip: &Clip, _: &mut gpui::App) {
            *self.0.borrow_mut() = clip.clone();
        }
    }
    let (view, cx) = open(cx, rich);
    let board = Rc::new(RefCell::new(Clip::default()));
    let installed = Rc::clone(&board);
    cx.update(|_, cx| clipboard::install(Board(installed), cx));
    cx.simulate_input("**hi**");
    cx.simulate_keystrokes("secondary-a secondary-c");
    let copied = board.borrow().clone();
    assert_eq!(copied.text.as_deref(), Some("hi"));
    assert!(copied.html.is_some(), "rich text carries its HTML");
    *board.borrow_mut() = Clip {
        html: Some("<p><em>from a browser</em></p>".into()),
        text: Some("from a browser".into()),
    };
    cx.simulate_keystrokes("right secondary-v");
    assert_eq!(plain(&view, cx), "hifrom a browser");
    assert!(
        debug(&view, cx).contains("_from a browser_"),
        "the HTML's formatting came along"
    );
}

/// Same keys in the same context only: the registry groups by keys and context, so an editor
/// binding over a kit binding in another context (Tab: `Indent` in the editor, the kit's
/// `FocusNext` around it) is not a clash. The editor hands such keys on when it has no use
/// for them; `text_editor_states.rs` checks Tab reaches the form and a modal's trap.
#[test]
fn the_editors_shortcuts_never_clash_with_the_kits_on_any_os() {
    use gpui::OperatingSystem;
    use kizuna_ui_kit::shortcuts::{ShortcutRegistry, actions::kit_shortcuts};
    let mut r = ShortcutRegistry::default();
    for s in kit_shortcuts()
        .into_iter()
        .chain(kizuna_ui_kit::text_editor::shortcuts())
    {
        r.register(s);
    }
    for os in [
        OperatingSystem::Mac,
        OperatingSystem::Windows,
        OperatingSystem::Linux,
    ] {
        let conflicts = r.conflicts(os);
        assert!(conflicts.is_empty(), "{os:?}: {conflicts:?}");
    }
}
