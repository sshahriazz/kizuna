//! A file card's Preview, headless (docs/04 §9.6 "Attachments"): Space or Enter on
//! the card's Preview button previews once; a click on the card gives it focus, so Space previews;
//! Space on its Download button downloads. A card without a preview (Windows, Linux) has no such
//! button and nothing previews.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent,
    Keystroke, Modifiers, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, point, px,
};
use kizuna_ui_kit::focus::window_keys;
use kizuna_ui_kit::media::{FilePreview, PreviewLook, SaveAct, SaveLook, SaveWords, file_card};
use kizuna_ui_kit::shortcuts::actions::PreviewFile;
use kizuna_ui_kit::theme::{Mode, Preferences};

type Done = Rc<RefCell<Vec<&'static str>>>;

struct Bench {
    root: FocusHandle,
    previews: bool,
    done: Done,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (saves, looks) = (Rc::clone(&self.done), Rc::clone(&self.done));
        let words = SaveWords {
            download: "Download report.pdf".into(),
            stop: "Stop".into(),
            progress: "Downloading".into(),
            open: "Open".into(),
            reveal: "Show in Finder".into(),
            try_again: "Try again".into(),
        };
        let preview = self.previews.then(|| FilePreview {
            look: PreviewLook::Idle,
            label: "Preview report.pdf".into(),
            stop: "Stop getting a preview of report.pdf".into(),
            progress: "Getting a preview of report.pdf".into(),
            on_preview: Rc::new(move |_, _, _| looks.borrow_mut().push("preview")),
        });
        window_keys(div().track_focus(&self.root))
            .size_full()
            .child(
                file_card("report", "report.pdf", "PDF · 4.8 MB")
                    .save(
                        SaveLook::Idle,
                        words,
                        Rc::new(move |act, _, _| {
                            if act == SaveAct::Download {
                                saves.borrow_mut().push("download");
                            }
                        }),
                    )
                    .preview(preview),
            )
    }
}

fn open(cx: &mut TestAppContext, previews: bool) -> (Done, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let done = Done::default();
    let (_, cx) = cx.add_window_view({
        let done = Rc::clone(&done);
        move |window, cx| {
            let root = cx.focus_handle();
            window.focus(&root, cx);
            Bench {
                root,
                previews,
                done,
            }
        }
    });
    cx.run_until_parked();
    (done, cx)
}

fn key(cx: &mut VisualTestContext, key: &str) {
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).unwrap_or_else(|e| panic!("{key}: {e}"));
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.run_until_parked();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// `key` held down: its repeats, without letting go.
fn repeats(cx: &mut VisualTestContext, key: &str) {
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).unwrap_or_else(|e| panic!("{key}: {e}"));
    for _ in 0..3 {
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: true,
            prefer_character_input: false,
        });
        cx.run_until_parked();
    }
}

fn taken(done: &Done) -> Vec<&'static str> {
    std::mem::take(&mut *done.borrow_mut())
}

#[gpui::test]
fn space_on_the_card_previews_once_and_on_download_downloads(cx: &mut TestAppContext) {
    let (done, cx) = open(cx, true);
    key(cx, "tab");
    key(cx, "space");
    assert_eq!(taken(&done), ["preview"], "the card's first Tab stop, once");
    key(cx, "enter");
    assert_eq!(taken(&done), ["preview"]);
    key(cx, "tab");
    key(cx, "space");
    assert_eq!(taken(&done), ["download"], "Space presses Download");
}

#[gpui::test]
fn a_click_on_the_card_takes_focus_for_space(cx: &mut TestAppContext) {
    let (done, cx) = open(cx, true);
    // Its name, away from its buttons.
    cx.simulate_click(point(px(80.), px(20.)), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(taken(&done), Vec::<&str>::new(), "a click opens nothing");
    let card = cx.update(|window, cx| window.focused(cx));
    key(cx, "space");
    assert_eq!(taken(&done), ["preview"]);
    assert_eq!(
        cx.update(|window, cx| window.focused(cx)),
        card,
        "closed, the previewer leaves the person on the card"
    );
}

#[gpui::test]
fn without_a_preview_the_card_is_as_it_was(cx: &mut TestAppContext) {
    let (done, cx) = open(cx, false);
    key(cx, "tab");
    key(cx, "space");
    assert_eq!(
        taken(&done),
        ["download"],
        "Download is the only Tab stop; nothing previews"
    );
}

#[gpui::test]
fn a_held_space_previews_nothing_more(cx: &mut TestAppContext) {
    let (done, cx) = open(cx, true);
    key(cx, "tab");
    key(cx, "space");
    assert_eq!(taken(&done), ["preview"]);
    repeats(cx, "space");
    assert_eq!(taken(&done), Vec::<&str>::new());
}

/// Asked for with no key at all (a menu), it previews too.
#[gpui::test]
fn the_action_alone_previews(cx: &mut TestAppContext) {
    let (done, cx) = open(cx, true);
    key(cx, "tab");
    cx.dispatch_action(PreviewFile);
    assert_eq!(taken(&done), ["preview"]);
    key(cx, "tab");
    assert_eq!(taken(&done), Vec::<&str>::new(), "once");
}
