//! What the composer adds to the editor, in a headless GPUI window: the `:` emoji list and
//! closed shortcodes; the keys left alone while an input method composes a word (Enter, Tab,
//! Esc, ↑ ↓: nothing is sent, picked or closed halfway through a Japanese word); a mention
//! source that answers later; files and pictures pasted; and a field as tall as its pane allows.

mod editor_support;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use editor_support::menus::{open_reduced, options, tree};
use editor_support::{focused, open, plain, rich};
use gpui::{
    App, ClipboardEntry, ClipboardItem, Context, Entity, EntityInputHandler as _, ExternalPaths,
    Image, ImageFormat, SharedString, TestAppContext, VisualTestContext, px, size,
};
use kizuna_rich_text::Mention;
use kizuna_ui_kit::TextEditor;
use kizuna_ui_kit::text_editor::{MentionOption, MentionSource, PastedFiles, TextEditorEvent};

thread_local! {
    /// Whether the server has answered who "zo" is.
    static ANSWERED: Cell<bool> = const { Cell::new(false) };
    static ASKED: Cell<usize> = const { Cell::new(0) };
    static PASTED: RefCell<Vec<PastedFiles>> = const { RefCell::new(Vec::new()) };
}

/// Zoe, once the server has answered.
struct Later;

impl MentionSource for Later {
    fn search(&self, _: &str, _: &App) -> Vec<MentionOption> {
        ASKED.set(ASKED.get() + 1);
        let zoe = MentionOption {
            mention: Mention::user("u9", "Zoe Baker"),
            detail: Some("@zoe".into()),
        };
        if ANSWERED.get() { vec![zoe] } else { vec![] }
    }

    fn nothing(&self, _: &str, _: &App) -> Option<SharedString> {
        (!ANSWERED.get()).then(|| "Searching members".into())
    }
}

fn composer(cx: &mut Context<TextEditor>) -> TextEditor {
    TextEditor::rich("Message", cx)
        .submit_on_enter(true)
        .emoji_shortcodes()
        .mentions(Later)
        .on_paste_files(|files, _| PASTED.with_borrow_mut(|p| p.push(files)))
}

/// How often the field asked to be sent.
fn sends(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> Rc<Cell<usize>> {
    let sent = Rc::new(Cell::new(0));
    let seen = Rc::clone(&sent);
    cx.update(|_, cx| {
        cx.subscribe(view, move |_, event: &TextEditorEvent, _| {
            if *event == TextEditorEvent::Submit {
                seen.set(seen.get() + 1);
            }
        })
        .detach();
    });
    sent
}

/// The input method composes `word`.
fn compose(view: &Entity<TextEditor>, word: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, word, None, window, cx);
        });
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_colon_and_two_letters_list_emoji_and_enter_picks_one(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, composer);
    let sent = sends(&view, cx);
    cx.simulate_input(":t");
    assert!(options(&view, cx).is_empty(), "one letter is too few");
    cx.simulate_input("ada");
    let listed = options(&view, cx);
    assert!(listed.len() <= 8, "{listed:?}");
    let first = listed.first().expect("tada is found");
    assert!(first.starts_with(">:party-popper:"), "{listed:?}");
    cx.simulate_keystrokes("enter");
    assert_eq!(plain(&view, cx).trim_end(), "🎉");
    assert_eq!(sent.get(), 0, "Enter picked, it didn't send");
    cx.simulate_keystrokes("enter");
    assert_eq!(sent.get(), 1, "with the list closed it sends");
}

#[gpui::test]
fn the_colon_list_moves_with_the_arrows_and_esc_closes_it_alone(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, composer);
    cx.simulate_input(":smile");
    let before = options(&view, cx);
    assert!(before.len() > 1, "{before:?}");
    cx.simulate_keystrokes("down");
    let after = options(&view, cx);
    assert!(
        after.get(1).is_some_and(|o| o.starts_with('>')),
        "{after:?}"
    );
    cx.simulate_keystrokes("escape");
    assert!(options(&view, cx).is_empty());
    // Closed for this word: typing on in it doesn't bring it back.
    cx.simulate_input("y");
    assert!(options(&view, cx).is_empty());
    assert_eq!(plain(&view, cx), ":smiley", "and nothing typed was lost");
}

#[gpui::test]
fn a_closed_shortcode_becomes_its_emoji_and_undo_gives_the_words_back(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, composer);
    cx.simulate_input("done :party-popper:");
    assert_eq!(plain(&view, cx).trim_end(), "done 🎉");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(plain(&view, cx), "done :party-popper:");
}

#[gpui::test]
fn colons_people_type_are_left_alone(cx: &mut TestAppContext) {
    for words in [
        "at 10:30:15",
        "http://ada",
        "a: b",
        ":nosuchemoji:",
        "x::tada",
    ] {
        let (view, cx) = open_reduced(cx, true, composer);
        cx.simulate_input(words);
        assert!(options(&view, cx).is_empty(), "{words}");
        assert_eq!(plain(&view, cx), words);
    }
}

#[gpui::test]
fn a_field_that_doesnt_ask_for_shortcodes_has_none(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, rich);
    cx.simulate_input(":tada");
    assert!(options(&view, cx).is_empty());
    cx.simulate_input(":");
    assert_eq!(plain(&view, cx), ":tada:");
}

#[gpui::test]
fn a_word_being_composed_keeps_enter_tab_and_the_arrows_to_itself(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, composer);
    let sent = sends(&view, cx);
    compose(&view, "にほん", cx);
    cx.simulate_keystrokes("up");
    cx.simulate_keystrokes("down");
    assert!(
        view.read_with(cx, |v, _| v.is_composing()),
        "still composing"
    );
    // Enter takes the word; it doesn't send half a message.
    cx.simulate_keystrokes("enter");
    assert!(!view.read_with(cx, |v, _| v.is_composing()));
    assert_eq!((plain(&view, cx).as_str(), sent.get()), ("にほん", 0));
    compose(&view, "ご", cx);
    cx.simulate_keystrokes("tab");
    assert_eq!(plain(&view, cx), "にほんご");
    assert!(focused(&view, cx), "Tab took the word, not the focus");
    cx.simulate_keystrokes("enter");
    assert_eq!(sent.get(), 1, "the next Enter sends");
}

#[gpui::test]
fn no_list_opens_while_a_word_is_composed_and_one_closed_stays_closed(cx: &mut TestAppContext) {
    ANSWERED.set(true);
    let (view, cx) = open_reduced(cx, true, composer);
    cx.simulate_input("@");
    assert_eq!(options(&view, cx), [">Zoe Baker"]);
    cx.simulate_keystrokes("escape");
    compose(&view, "ぞ", cx);
    assert!(
        options(&view, cx).is_empty(),
        "its keys are the input method's"
    );
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.replace_text_in_range(None, "ぞえ", window, cx)
        });
    });
    cx.run_until_parked();
    assert!(options(&view, cx).is_empty(), "Esc had closed it");
    assert_eq!(plain(&view, cx), "@ぞえ");
}

#[gpui::test]
fn people_answered_later_come_into_the_open_list(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, composer);
    cx.simulate_input("@zo");
    assert!(options(&view, cx).is_empty());
    let heard = tree(cx).to_string();
    assert!(heard.contains("Searching members"), "{heard}");
    assert_eq!(
        view.read_with(cx, |v, _| v.mention_query()).as_deref(),
        Some("zo")
    );
    // Drawing asks nobody: only typing and an answer do.
    let asked = ASKED.get();
    for _ in 0..5 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert_eq!(ASKED.get(), asked);

    ANSWERED.set(true);
    view.update(cx, |v, cx| v.refresh_mentions(cx));
    cx.run_until_parked();
    assert_eq!(options(&view, cx), [">Zoe Baker"]);
    cx.simulate_keystrokes("enter");
    assert_eq!(plain(&view, cx).trim_end(), "@Zoe Baker");
    // With no list open an answer opens none.
    view.update(cx, |v, cx| v.refresh_mentions(cx));
    assert!(options(&view, cx).is_empty());
    assert_eq!(view.read_with(cx, |v, _| v.mention_query()), None);
}

fn picture() -> Image {
    Image {
        format: ImageFormat::Png,
        bytes: vec![1, 2, 3],
        id: 1,
    }
}

fn copy(entries: Vec<ClipboardEntry>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem { entries }));
}

#[gpui::test]
fn files_and_pictures_pasted_go_to_the_fields_owner_and_words_stay_words(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, composer);
    let paths = vec![PathBuf::from("/a/plan.pdf"), PathBuf::from("/a/b.png")];
    copy(
        vec![
            ClipboardEntry::ExternalPaths(ExternalPaths(paths.clone().into())),
            ClipboardEntry::String("/a/plan.pdf".to_owned().into()),
        ],
        cx,
    );
    cx.simulate_keystrokes("secondary-v");
    copy(vec![ClipboardEntry::Image(picture())], cx);
    cx.simulate_keystrokes("secondary-v");
    assert_eq!(
        PASTED.take(),
        [
            PastedFiles::Paths(paths),
            PastedFiles::Picture {
                format: ImageFormat::Png,
                bytes: vec![1, 2, 3],
            },
        ]
    );
    assert_eq!(plain(&view, cx), "", "no path is typed");

    // Cells copied from a spreadsheet: words, with a picture of them.
    copy(
        vec![
            ClipboardEntry::Image(picture()),
            ClipboardEntry::String("one two".to_owned().into()),
        ],
        cx,
    );
    cx.simulate_keystrokes("secondary-v");
    assert!(PASTED.take().is_empty());
    assert_eq!(plain(&view, cx), "one two");
}

#[gpui::test]
fn a_field_is_as_tall_as_its_pane_allows_not_the_window(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    cx.simulate_resize(size(px(800.0), px(1000.0)));
    let tall = |view: &Entity<TextEditor>, cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let (_, visible, _) = view.read_with(cx, |v, _| v.text_box()).expect("drawn");
        visible
    };
    for _ in 0..80 {
        cx.simulate_keystrokes("shift-enter");
    }
    let of_window = tall(&view, cx);
    let pane = Rc::new(Cell::new(px(0.0)));
    view.update(cx, |v, _| v.set_pane(Rc::clone(&pane)));
    assert_eq!(tall(&view, cx), of_window, "not measured yet: the window's");
    pane.set(px(500.0));
    let of_pane = tall(&view, cx);
    assert!(
        (f32::from(of_pane) - f32::from(of_window) / 2.0).abs() < 1.0,
        "{of_pane:?} of a pane half the window's height, {of_window:?} before"
    );
}
