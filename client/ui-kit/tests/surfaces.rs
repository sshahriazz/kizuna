//! K11's components in a headless window: a card presses by Enter and Space as any control
//! does and a disabled one doesn't; what a screen reader hears from cards, headings, sections,
//! text, dividers and scroll areas; and a page body scrolls its column through its owner's
//! handle.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent,
    Keystroke, ParentElement as _, Render, ScrollHandle, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::card::{card, panel, well};
use kizuna_ui_kit::heading::{SectionKind, headline, page_title, section};
use kizuna_ui_kit::layout::{divider, page_body};
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::text::{caption, secondary, strong};
use kizuna_ui_kit::theme::Preferences;
use kizuna_ui_kit::traits::{Clickable as _, Disableable as _};

struct Page {
    root: FocusHandle,
    cards: [FocusHandle; 3],
    clicks: Rc<Cell<usize>>,
    scroll: ScrollHandle,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let press = |clicks: &Rc<Cell<usize>>| {
            let clicks = Rc::clone(clicks);
            move |_: &gpui::ClickEvent, _: &mut Window, _: &mut gpui::App| {
                clicks.set(clicks.get() + 1);
            }
        };
        let body = page_body("page")
            .track(&self.scroll)
            .child(page_title("title", "Settings").intro("Everything about you."))
            .child(
                section("cards", "Cards")
                    .about("Three of them.")
                    .child(
                        card("post", "Spacing audit")
                            .focusable(&self.cards[0])
                            .on_click(press(&self.clicks))
                            .child(strong("Spacing audit")),
                    )
                    .child(
                        card("off", "Voice calls")
                            .focusable(&self.cards[1])
                            .disabled(true)
                            .on_click(press(&self.clicks)),
                    )
                    .child(
                        card("create", "Create a workspace")
                            .focusable(&self.cards[2])
                            .choice(true)
                            .on_click(press(&self.clicks)),
                    )
                    .child(
                        card("invite", "Invite")
                            .header("Kizuna Core")
                            .header_detail("128 members"),
                    ),
            )
            .child(
                section("people", "Direct messages")
                    .kind(SectionKind::Label)
                    .child(caption("Aiko").readable("aiko")),
            )
            .child(divider().label("today", "Today"))
            .child(panel().named("profile", "Profile").child(secondary("Aiko")))
            .child(
                well().child(
                    scroll_area("log")
                        .max_height(px(80.0))
                        .label("Sync log")
                        .child(caption("12:00 synced").readable("entry")),
                ),
            )
            .child(headline("welcome", "Welcome").level(2))
            // Tall enough to scroll in any identity.
            .children((0..40).map(|n| div().h(px(24.0)).child(format!("Row {n}"))));
        div().track_focus(&self.root).size_full().child(body)
    }
}

struct Opened<'a> {
    cx: &'a mut VisualTestContext,
    cards: [FocusHandle; 3],
    clicks: Rc<Cell<usize>>,
    scroll: ScrollHandle,
}

fn open(cx: &mut TestAppContext) -> Opened<'_> {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let clicks = Rc::new(Cell::new(0));
    let scroll = ScrollHandle::new();
    let (view, cx) = cx.add_window_view({
        let (clicks, scroll) = (Rc::clone(&clicks), scroll.clone());
        move |window, cx| {
            let root = cx.focus_handle();
            window.focus(&root, cx);
            Page {
                root,
                cards: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
                clicks,
                scroll,
            }
        }
    });
    cx.update(|window, _| window.set_window_title("Surfaces"));
    cx.simulate_resize(size(px(640.0), px(480.0)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let cards = cx.update(|_, cx| view.read(cx).cards.clone());
    Opened {
        cx,
        cards,
        clicks,
        scroll,
    }
}

fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// Focuses `handle`, then presses and lets go of each key in turn (a press lands on key up).
fn press_keys(cx: &mut VisualTestContext, handle: &FocusHandle, keys: &[&str]) {
    cx.update(|window, cx| window.focus(handle, cx));
    cx.run_until_parked();
    let os = cx.update(|_, cx| cx.platform_info().os);
    for key in keys {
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
}

fn find<'a>(tree: &'a Snapshot, role: &str, label: &str) -> Option<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
}

#[gpui::test]
fn a_card_presses_by_enter_and_space_and_a_disabled_one_never(cx: &mut TestAppContext) {
    let t = open(cx);
    press_keys(t.cx, &t.cards[0], &["enter", "space"]);
    assert_eq!(t.clicks.get(), 2, "Enter and Space press a focused card");
    press_keys(t.cx, &t.cards[1], &["enter", "space"]);
    assert_eq!(t.clicks.get(), 2, "a disabled card does nothing");
    // Tab goes from the first card to the choice card, over the disabled one.
    let card = t.cards[0].clone();
    t.cx.update(|window, cx| window.focus(&card, cx));
    t.cx.update(|window, cx| window.focus_next(cx));
    t.cx.run_until_parked();
    let on_choice = t.cx.update(|window, _| t.cards[2].is_focused(window));
    assert!(on_choice, "Tab skips the disabled card");
}

#[gpui::test]
fn screen_readers_hear_each_part_by_its_role_and_name(cx: &mut TestAppContext) {
    let t = open(cx);
    let tree = snapshot(t.cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let level = |role: &str, label: &str| {
        find(&tree, role, label)
            .unwrap_or_else(|| panic!("{role} \"{label}\" is in the tree"))
            .states
            .clone()
    };
    assert!(level("Heading", "Settings").contains(&"level 1".to_owned()));
    assert!(
        find(&tree, "Label", "Everything about you.").is_some(),
        "the intro"
    );
    assert!(level("Heading", "Cards").contains(&"level 2".to_owned()));
    assert!(
        find(&tree, "Group", "Cards").is_some(),
        "a section is a named group"
    );
    assert!(find(&tree, "Label", "Three of them.").is_some(), "its line");
    assert!(find(&tree, "Button", "Spacing audit").is_some_and(|n| n.focusable));
    assert!(
        find(&tree, "RadioButton", "Create a workspace")
            .is_some_and(|n| n.states.contains(&"toggled true".to_owned())),
        "a chosen choice card is a checked radio"
    );
    assert!(
        find(&tree, "Group", "Invite").is_some(),
        "a card with no action"
    );
    assert!(level("Heading", "Kizuna Core").contains(&"level 3".to_owned()));
    assert!(
        find(&tree, "Heading", "Direct messages").is_none(),
        "a group label is not a heading"
    );
    assert!(
        find(&tree, "Group", "Direct messages").is_some(),
        "it names its group"
    );
    assert!(
        find(&tree, "Label", "Today").is_some(),
        "a divider's label is read"
    );
    assert!(find(&tree, "Group", "Profile").is_some(), "a named panel");
    assert!(
        find(&tree, "ScrollView", "Sync log").is_some(),
        "a named scroll area"
    );
    assert!(level("Heading", "Welcome").contains(&"level 2".to_owned()));
}

#[gpui::test]
fn a_page_body_scrolls_through_its_owners_handle(cx: &mut TestAppContext) {
    let t = open(cx);
    let max = t.scroll.max_offset().y;
    assert!(max > px(0.0), "the column is taller than the window");
    t.scroll.set_offset(gpui::point(px(0.0), -max));
    t.cx.update(|window, _| window.refresh());
    t.cx.run_until_parked();
    assert_eq!(t.scroll.offset().y, -max, "the owner moves the page");
}
