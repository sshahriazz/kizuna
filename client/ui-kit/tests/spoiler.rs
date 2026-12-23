//! A message's spoilers in a headless window (docs/04 §9.3 "Rich text"; G40): hidden from the
//! reader until shown, each with a Tab stop of its own beside the words, "Show spoiler" while
//! hidden and "Hide spoiler, …" once shown, Enter or Space toggling it; the author's own show
//! with no stop; a link inside a hidden spoiler waits until it shows.
//!
//! The pointer half (a click on the hidden words shows them) is `line.rs`'s unit tests: a
//! headless window shapes no glyphs, so it has no words to click.

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent,
    Keystroke, ParentElement as _, Render, SharedString, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::focus::window_keys;
use kizuna_ui_kit::message::{BodyBlock, Marks, Run, message_body};
use kizuna_ui_kit::theme::{Mode, Preferences};

struct Bench {
    root: FocusHandle,
}

fn run(text: &'static str, marks: Marks) -> Run {
    Run {
        text: text.into(),
        marks,
    }
}

fn spoiler() -> Marks {
    Marks {
        spoiler: true,
        ..Marks::default()
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let link = Marks {
            spoiler: true,
            link: Some(SharedString::new_static("https://kizuna.chat")),
            ..Marks::default()
        };
        let theirs = BodyBlock::line(&[
            run("The winner: ", Marks::default()),
            run("8 px", spoiler()),
            run(", see ", Marks::default()),
            run("the notes", link),
        ]);
        let yours = BodyBlock::line(&[run("Mine: ", Marks::default()), run("12 px", spoiler())]);
        window_keys(div().track_focus(&self.root))
            .size_full()
            .flex()
            .flex_col()
            .child(message_body("theirs", vec![theirs]))
            .child(message_body("yours", vec![yours]).own(true))
    }
}

fn open(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let (_view, cx) = cx.add_window_view(|window, cx| {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        Bench { root }
    });
    cx.update(|window, _| window.set_window_title("Spoilers"));
    cx.simulate_resize(size(px(640.), px(400.)));
    cx.run_until_parked();
    cx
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

fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// The buttons heard, in order, and the one focused.
fn buttons(cx: &mut VisualTestContext) -> (Vec<String>, Option<String>) {
    let tree = snapshot(cx);
    let mut all = Vec::new();
    let mut focused = None;
    for (_, node) in tree.root.walk() {
        if node.role == "Button" || node.role == "Link" {
            let label = node.label.clone().unwrap_or_default();
            if node.focused {
                focused = Some(label.clone());
            }
            all.push(label);
        }
    }
    (all, focused)
}

#[gpui::test]
fn a_spoiler_shows_and_hides_from_its_tab_stop(cx: &mut TestAppContext) {
    let cx = open(cx);
    let tree = snapshot(cx);
    let words: Vec<String> = tree
        .root
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "Label")
        .filter_map(|(_, n)| n.label.clone())
        .collect();
    assert!(
        words
            .iter()
            .any(|w| w == "The winner: (spoiler), see (spoiler)"),
        "hidden words never reach a screen reader: {words:?}"
    );
    assert!(
        words
            .iter()
            .all(|w| !w.contains("8 px") && !w.contains("the notes")),
        "{words:?}"
    );
    let (heard, _) = buttons(cx);
    assert_eq!(
        heard,
        ["Show spoiler", "Show spoiler"],
        "one stop per hidden spoiler; the link inside waits; yours has none"
    );

    key(cx, "tab");
    let (_, focused) = buttons(cx);
    assert_eq!(focused.as_deref(), Some("Show spoiler"));
    key(cx, "enter");
    let (heard, focused) = buttons(cx);
    assert_eq!(
        focused.as_deref(),
        Some("Hide spoiler, 8 px"),
        "shown: its words follow; focus stays"
    );
    assert_eq!(heard, ["Hide spoiler, 8 px", "Show spoiler"]);

    // The second spoiler shown: its link is a stop of its own now.
    key(cx, "tab");
    key(cx, "space");
    let (heard, _) = buttons(cx);
    assert_eq!(heard.len(), 3, "{heard:?}");
    assert!(
        heard.contains(&"Hide spoiler, the notes".to_owned()),
        "{heard:?}"
    );

    // Hidden again from its stop.
    key(cx, "shift-tab");
    key(cx, "enter");
    let (heard, _) = buttons(cx);
    assert_eq!(heard[0], "Show spoiler", "{heard:?}");
}

/// "[see ||the twist||](url)": a link around a hidden spoiler, from before it.
struct Around {
    root: FocusHandle,
}

impl Render for Around {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let url = Some(SharedString::new_static("https://kizuna.chat/twist"));
        let link = Marks {
            link: url.clone(),
            ..Marks::default()
        };
        let hidden_link = Marks {
            link: url,
            spoiler: true,
            ..Marks::default()
        };
        let line = BodyBlock::line(&[run("see ", link), run("the twist", hidden_link)]);
        window_keys(div().track_focus(&self.root))
            .size_full()
            .child(message_body("around", vec![line]))
    }
}

#[gpui::test]
fn a_link_around_a_hidden_spoiler_waits_until_it_shows(cx: &mut TestAppContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let (_view, cx) = cx.add_window_view(|window, cx| {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        Around { root }
    });
    cx.update(|window, _| window.set_window_title("Spoilers"));
    cx.simulate_resize(size(px(640.), px(400.)));
    cx.run_until_parked();
    let (heard, _) = buttons(cx);
    assert_eq!(
        heard,
        ["Show spoiler"],
        "no link stop while any of it is hidden (its start shows)"
    );
    let tree = snapshot(cx);
    let words: Vec<String> = tree
        .root
        .walk()
        .into_iter()
        .filter_map(|(_, n)| n.label.clone())
        .collect();
    assert!(
        words.iter().all(|w| !w.contains("twist")),
        "the hidden words are never heard: {words:?}"
    );
    key(cx, "tab");
    key(cx, "enter");
    let (heard, _) = buttons(cx);
    assert!(
        heard.contains(&"see the twist".to_owned()),
        "shown: the link is a stop, named by its words: {heard:?}"
    );
}
