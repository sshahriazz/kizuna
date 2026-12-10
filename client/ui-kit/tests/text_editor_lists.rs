//! The `/` and `@` lists in a headless GPUI window (K8b): choosing an option closes the list
//! at once (§7.3 row 10); the `@` highlight goes to the best match of a new query, as the `/`
//! list's does, and stays on the same person when the same query is answered again in another
//! order; the options screen readers hear are keyed on what they are; and the list sits at its
//! sigil as the text re-wraps, a list's width wide (§9.9).

mod editor_support;

use std::cell::Cell;

use editor_support::menus::{open_reduced, options, tree};
use editor_support::rich;
use gpui::{App, Entity, TestAppContext, VisualTestContext, px, size};
use kizuna_rich_text::Mention;
use kizuna_ui_kit::text_editor::{MentionOption, MentionSource};
use kizuna_ui_kit::{ActiveTheme as _, TextEditor};

thread_local! {
    /// Set by a test to stand for the people behind the source changing: the same query is
    /// answered again, the last answer first.
    static ROTATED: Cell<bool> = const { Cell::new(false) };
}

/// People found by a piece of their name, in reverse order once something is typed: the
/// answers change order as the query grows.
struct Reordering;

impl MentionSource for Reordering {
    fn search(&self, query: &str, _: &App) -> Vec<MentionOption> {
        let mut found: Vec<MentionOption> = [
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
        .collect();
        if !query.is_empty() {
            found.reverse();
        }
        if ROTATED.get() {
            found.rotate_right(1);
        }
        found
    }
}

/// The accesskit id of the option heard as `label`, and whether it is selected.
fn option_node(cx: &mut VisualTestContext, label: &str) -> Option<(String, bool)> {
    let tree = tree(cx);
    tree["nodes"].as_object()?.values().find_map(|node| {
        let aria = &node["aria"];
        (aria["role"] == "ListBoxOption" && aria["label"] == label).then(|| {
            let id = node["accesskit_id"].as_str().unwrap_or_default().to_owned();
            (id, aria["selected"] == true)
        })
    })
}

#[gpui::test]
fn choosing_an_option_closes_the_list_at_once(cx: &mut TestAppContext) {
    // Real motion: an Esc fades the list out, a choice doesn't.
    let (view, cx) = open_reduced(cx, false, rich);
    cx.simulate_input("/quo");
    assert!(cx.debug_bounds("listbox-popup").is_some());
    cx.simulate_keystrokes("enter");
    assert!(!view.read_with(cx, |v, _| v.popup_open()));
    assert!(
        cx.debug_bounds("listbox-popup").is_none(),
        "gone with no exit, before any frame"
    );
}

fn people(cx: &mut gpui::Context<TextEditor>) -> TextEditor {
    TextEditor::rich("Message", cx).mentions(Reordering)
}

/// The text the editor holds after Enter.
fn pick(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> String {
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| v.editor().plain_text())
}

#[gpui::test]
fn an_untouched_highlight_follows_the_top_match(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, false, people);
    cx.simulate_input("@");
    assert_eq!(
        options(&view, cx),
        [">Mei Chen", " Mateo Silva", " Aiko Tanaka"]
    );
    // "e" finds Mei and Mateo, in the other order: the new best match is highlighted.
    cx.simulate_input("e");
    assert_eq!(options(&view, cx), [">Mateo Silva", " Mei Chen"]);
    assert_eq!(pick(&view, cx), "@Mateo Silva ");
}

#[gpui::test]
fn a_moved_highlight_stays_on_its_person_when_the_same_query_is_answered_again(
    cx: &mut TestAppContext,
) {
    let (view, cx) = open_reduced(cx, false, people);
    cx.simulate_input("@i");
    cx.simulate_keystrokes("down");
    assert_eq!(
        options(&view, cx),
        [" Aiko Tanaka", ">Mateo Silva", " Mei Chen"]
    );
    // The app asks again with the same query and the answer comes back in another order:
    // the highlight is still on Mateo, neither the top nor the second place.
    ROTATED.set(true);
    cx.update(|_, cx| view.update(cx, |v, cx| v.update_editor(cx, |_| {})));
    assert_eq!(
        options(&view, cx),
        [" Mei Chen", " Aiko Tanaka", ">Mateo Silva"]
    );
    assert_eq!(pick(&view, cx), "@Mateo Silva ");
}

#[gpui::test]
fn a_moved_highlight_goes_to_the_top_match_when_the_query_changes(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, false, people);
    cx.simulate_input("@");
    cx.simulate_keystrokes("down");
    assert_eq!(
        options(&view, cx),
        [" Mei Chen", ">Mateo Silva", " Aiko Tanaka"]
    );
    // A new query starts over at its best match, as the `/` list does, even though Mateo is
    // still found.
    cx.simulate_input("a");
    assert_eq!(options(&view, cx), [">Aiko Tanaka", " Mateo Silva"]);
    assert_eq!(pick(&view, cx), "@Aiko Tanaka ");
}

#[gpui::test]
fn the_options_heard_are_keyed_on_what_they_are(cx: &mut TestAppContext) {
    let (_, cx) = open_reduced(cx, false, rich);
    cx.simulate_input("/");
    let (text, on) = option_node(cx, "Text").expect("Text is heard");
    assert!(on, "the top match is the active option");
    let (bulleted, _) = option_node(cx, "Bulleted list").expect("Bulleted list is heard");
    // A new top match is a new active descendant, not the first place renamed.
    cx.simulate_input("bul");
    let (now, on) = option_node(cx, "Bulleted list").expect("still heard");
    assert!(on);
    assert_eq!(now, bulleted, "the same option keeps its node");
    assert_ne!(now, text);
}

#[gpui::test]
fn the_list_follows_its_sigil_as_the_text_rewraps(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, rich);
    cx.simulate_input("aaaa bbbb cccc dddd eeee ffff gggg hhhh /");
    let start = view.read_with(cx, |v, _| v.editor().text().len()) - 1;
    let sigil = |view: &Entity<TextEditor>, cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| v.caret_bounds(start))
            .expect("laid out")
    };
    let (before, list) = (
        sigil(&view, cx),
        cx.debug_bounds("listbox-popup").expect("drawn"),
    );
    let width = cx.update(|_, cx| cx.theme().layout.menu_list_width);
    let panel = cx.debug_bounds("menu-panel").map(|b| b.size.width);
    assert!(
        panel.is_none_or(|w| w == width) && list.size.width >= width,
        "a list's width: {list:?} {panel:?}"
    );
    // Narrower: the line wraps and the sigil moves down; the list goes with it.
    cx.simulate_resize(size(px(160.0), px(800.0)));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let after = sigil(&view, cx);
    assert!(
        after.top() > before.top(),
        "re-wrapped: {before:?} {after:?}"
    );
    let moved = cx.debug_bounds("listbox-popup").expect("still drawn");
    assert_eq!(
        moved.top() - list.top(),
        after.top() - before.top(),
        "it keeps its place at the sigil"
    );
}
