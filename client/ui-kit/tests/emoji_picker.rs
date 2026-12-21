//! The emoji picker in a headless window (docs/04 §8.8.4's keyboard table and accessible
//! names): it opens on its search field as a dialog named after its opener, the add chip heard
//! expanded; ↓ enters the grid, whose cell is its active descendant, named by its CLDR name;
//! the arrows move in reading order across headings, Home End to the row's ends, ⌘↑ ⌘↓ to the
//! first and last emoji; typing goes to the search, whose results replace the grid with their
//! count in the live region; Enter picks and closes, Shift+Enter picks and stays; Esc clears
//! the search, then closes, and focus goes back to the add chip; Tab goes field, tabs, grid,
//! skin-tone button; the skin tones are a radio group whose choice re-tones the grid; ⌥Enter,
//! Shift+F10 and a right-click list a cell's variants; Page Up and Page Down go by the rows in
//! view; Space picks and closes; each cell is described by its category, which the live region
//! says as the keyboard crosses into it; the keyboard's cell is lit for the keyboard only, so
//! Always show focus rings adds no plate after the pointer moves.

mod menu_support;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use kizuna_ui_kit::chip::add_reaction_chip;
use kizuna_ui_kit::emoji::{EmojiPicker, Opener, PickerEvent, SkinTone, prefs};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::overlay::{Kind, Side, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::theme::{self, Mode, Preferences};
use menu_support::{drawn, heard, key, snapshot};

type Picked = Rc<RefCell<Vec<(String, bool)>>>;

struct Host {
    root: FocusHandle,
    add: FocusHandle,
    bounds: TriggerBounds,
    slot: Slot<EmojiPicker>,
    picked: Picked,
}

impl Host {
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.bounds.get();
        let picker = self.slot.open(
            Kind::Popover,
            |h: &mut Self| &mut h.slot,
            move |window, cx| EmojiPicker::new(Opener::Reaction, trigger, Side::Below, window, cx),
            window,
            cx,
        );
        let picked = Rc::clone(&self.picked);
        let heard = cx.subscribe(&picker, move |_, _, event: &PickerEvent, _| {
            let PickerEvent::Picked { emoji, stay } = event;
            picked.borrow_mut().push((emoji.to_string(), *stay));
        });
        self.slot.keep(heard);
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.slot.is_open();
        let root = div()
            .id("host")
            .track_focus(&self.root)
            .size_full()
            .p(px(16.))
            .child(
                div()
                    .relative()
                    .w(px(60.))
                    .child(
                        add_reaction_chip("add")
                            .focusable(&self.add)
                            .expanded(open)
                            .on_click(cx.listener(|h, _, window, cx| h.open(window, cx))),
                    )
                    .child(self.bounds.track()),
            );
        focus::window_keys(root).children(self.slot.render())
    }
}

struct Opened<'a> {
    cx: &'a mut VisualTestContext,
    picked: Picked,
}

/// A window with the add chip, its picker open from the keyboard, motion zeroed.
fn open(cx: &mut TestAppContext) -> Opened<'_> {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
    let picked = Picked::default();
    let (host, cx) = cx.add_window_view({
        let picked = Rc::clone(&picked);
        move |window, cx| {
            let root = cx.focus_handle();
            window.focus(&root, cx);
            Host {
                slot: Slot::new(&root),
                root,
                add: cx.focus_handle().tab_stop(true),
                bounds: TriggerBounds::new(),
                picked,
            }
        }
    });
    cx.simulate_resize(size(px(800.), px(700.)));
    cx.run_until_parked();
    cx.simulate_mouse_move(point(px(790.), px(690.)), None, Modifiers::none());
    let add = host.read_with(cx, |h, _| h.add.clone());
    cx.update(|window, cx| window.focus(&add, cx));
    cx.run_until_parked();
    key(cx, "enter");
    Opened { cx, picked }
}

fn typed(t: &mut Opened<'_>, keys: &[&str]) {
    for k in keys {
        key(t.cx, k);
    }
}

/// What a screen reader is on: the active descendant (a grid cell, a tone, a variant) while
/// its container holds focus, else what holds focus.
fn on(cx: &mut VisualTestContext) -> String {
    let followed = |dump: &serde_json::Value| {
        let key = dump.get("active_descendant_focus")?.as_str()?;
        let aria = dump.get("nodes")?.get(key)?.get("aria")?;
        let text = |k: &str| aria.get(k).and_then(serde_json::Value::as_str);
        Some(format!(
            "{} \"{}\"",
            text("role")?,
            text("label").unwrap_or_default()
        ))
    };
    let _ = snapshot(cx);
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    let dump: serde_json::Value = serde_json::from_str(&json).expect("the dump is JSON");
    followed(&dump).unwrap_or_else(|| menu_support::on(cx))
}

/// The description of the grid's active descendant (its category), if any.
fn described(cx: &mut VisualTestContext) -> Option<String> {
    let _ = snapshot(cx);
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    let dump: serde_json::Value = serde_json::from_str(&json).expect("the dump is JSON");
    let key = dump.get("active_descendant_focus")?.as_str()?;
    let aria = dump.get("nodes")?.get(key)?.get("aria")?;
    aria.get("description")?.as_str().map(str::to_owned)
}

/// What the live region says now, if anything.
fn live(t: &mut Opened<'_>) -> Option<String> {
    snapshot(t.cx)
        .root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .find(|n| n.role == "Status")
        .and_then(|n| n.label.clone())
}

#[gpui::test]
fn it_opens_on_the_search_field_as_a_named_dialog(cx: &mut TestAppContext) {
    let t = open(cx);
    assert!(
        drawn(t.cx, "emoji-picker-layer"),
        "Enter on the add chip opens it"
    );
    assert!(heard(t.cx, "Dialog", "Add a reaction").is_some());
    assert!(
        on(t.cx).contains("Search emoji"),
        "focus is on the field: {}",
        on(t.cx)
    );
    let chip = heard(t.cx, "Button", "Add reaction").expect("the add chip");
    assert!(
        chip.contains("expanded"),
        "heard expanded while open: {chip}"
    );
    assert!(heard(t.cx, "TabList", "Categories").is_some());
    assert!(
        heard(t.cx, "Tab", "Animals and nature").is_some(),
        "icon tabs are named"
    );
    assert!(heard(t.cx, "Grid", "Emoji").is_some());
    assert!(heard(t.cx, "RowHeader", "Frequently used").is_some());
    assert!(heard(t.cx, "Button", "Skin tone: default").is_some());
    assert!(t.picked.borrow().is_empty());
}

#[gpui::test]
fn the_arrows_move_in_reading_order_across_headings(cx: &mut TestAppContext) {
    let mut t = open(cx);
    let at = |t: &mut Opened<'_>, k: &str| {
        key(t.cx, k);
        on(t.cx)
    };
    assert_eq!(
        at(&mut t, "down"),
        "GridCell \"thumbs up\"",
        "↓ from the field"
    );
    assert_eq!(at(&mut t, "right"), "GridCell \"red heart\"");
    assert_eq!(
        at(&mut t, "down"),
        "GridCell \"grinning face with big eyes\"",
        "across the heading, in the same column"
    );
    assert_eq!(at(&mut t, "home"), "GridCell \"grinning face\"");
    assert_eq!(at(&mut t, "end"), "GridCell \"loudly crying face\"");
    assert_eq!(
        at(&mut t, "up"),
        "GridCell \"eyes\"",
        "a short row: its last cell"
    );
    assert_eq!(at(&mut t, "cmd-down"), "GridCell \"flag: Wales\"");
    assert_eq!(at(&mut t, "cmd-up"), "GridCell \"thumbs up\"");
}

#[gpui::test]
fn enter_picks_and_closes_and_shift_enter_picks_and_stays(cx: &mut TestAppContext) {
    let mut t = open(cx);
    typed(&mut t, &["down", "shift-enter"]);
    assert_eq!(*t.picked.borrow(), [("👍".to_owned(), true)]);
    assert!(drawn(t.cx, "emoji-picker-layer"), "Shift+Enter stays open");
    key(t.cx, "enter");
    assert_eq!(t.picked.borrow().len(), 2);
    assert_eq!(t.picked.borrow()[1], ("👍".to_owned(), false));
    assert!(
        !drawn(t.cx, "emoji-picker-layer"),
        "Enter closes it at once"
    );
    assert_eq!(
        on(t.cx),
        "Button \"Add reaction\"",
        "focus goes back to the trigger"
    );
    let uses = t.cx.update(|_, cx| prefs::get(cx).count("👍"));
    assert_eq!(uses, 2, "each pick counts one use");
}

#[gpui::test]
fn typing_goes_to_the_search_and_esc_clears_then_closes(cx: &mut TestAppContext) {
    let mut t = open(cx);
    typed(&mut t, &["down", "c", "a", "t"]);
    assert!(
        on(t.cx).contains("Search emoji"),
        "typing in the grid goes to the field"
    );
    assert!(
        heard(t.cx, "RowHeader", "Results").is_some(),
        "results replace the grid"
    );
    assert!(heard(t.cx, "RowHeader", "Frequently used").is_none());
    let count = live(&mut t).expect("the count is announced");
    assert!(count.ends_with(" emoji"), "{count}");
    key(t.cx, "escape");
    assert!(
        heard(t.cx, "RowHeader", "Frequently used").is_some(),
        "Esc clears the search"
    );
    assert!(drawn(t.cx, "emoji-picker-layer"));
    key(t.cx, "escape");
    assert!(!drawn(t.cx, "emoji-picker-layer"), "a second Esc closes it");
    assert_eq!(on(t.cx), "Button \"Add reaction\"");
    assert!(t.picked.borrow().is_empty());
}

#[gpui::test]
fn enter_in_the_field_picks_the_first_result(cx: &mut TestAppContext) {
    let mut t = open(cx);
    t.cx.simulate_input("zzzz");
    assert_eq!(
        live(&mut t).as_deref(),
        Some("0 emoji"),
        "no results, said politely"
    );
    key(t.cx, "enter");
    assert!(t.picked.borrow().is_empty(), "nothing to pick");
    for _ in 0..4 {
        key(t.cx, "backspace");
    }
    t.cx.simulate_input("eyes");
    key(t.cx, "enter");
    assert_eq!(t.picked.borrow().len(), 1);
    assert!(!t.picked.borrow()[0].1, "and closes");
}

#[gpui::test]
fn tab_goes_field_tabs_grid_skin_tone(cx: &mut TestAppContext) {
    let t = open(cx);
    key(t.cx, "tab");
    assert!(
        on(t.cx).starts_with("Tab "),
        "the selected tab: {}",
        on(t.cx)
    );
    key(t.cx, "tab");
    assert!(on(t.cx).starts_with("GridCell "), "the grid: {}", on(t.cx));
    key(t.cx, "tab");
    assert_eq!(on(t.cx), "Button \"Skin tone: default\"");
}

#[gpui::test]
fn the_skin_tones_are_a_radio_group_and_retone_the_grid(cx: &mut TestAppContext) {
    let mut t = open(cx);
    typed(&mut t, &["tab", "tab", "tab", "enter"]);
    assert!(heard(t.cx, "RadioGroup", "Skin tone").is_some());
    assert_eq!(on(t.cx), "RadioButton \"Default skin tone\"");
    key(t.cx, "right");
    assert_eq!(on(t.cx), "RadioButton \"Light skin tone\"");
    let tone = t.cx.update(|_, cx| prefs::get(cx).tone());
    assert_eq!(tone, SkinTone::Light, "the arrows choose");
    key(t.cx, "escape");
    assert!(
        drawn(t.cx, "emoji-picker-layer"),
        "Esc closes the tones only"
    );
    assert_eq!(on(t.cx), "Button \"Skin tone: light\"");
    assert!(
        heard(t.cx, "GridCell", "thumbs up: light skin tone").is_some(),
        "the grid shows your tone"
    );
}

#[gpui::test]
fn alt_enter_lists_a_cells_variants(cx: &mut TestAppContext) {
    let mut t = open(cx);
    typed(&mut t, &["down", "alt-enter"]);
    let list = heard(t.cx, "ListBox", "Variants of thumbs up").expect("the variants");
    assert!(list.contains("ListBox"), "{list}");
    assert_eq!(
        on(t.cx),
        "ListBoxOption \"thumbs up\"",
        "the base first (§8.8.4: 6 choices)"
    );
    assert!(heard(t.cx, "ListBoxOption", "thumbs up: dark skin tone").is_some());
    typed(&mut t, &["right", "right", "enter"]);
    assert_eq!(*t.picked.borrow(), [("👍🏼".to_owned(), false)]);
    let tone = t.cx.update(|_, cx| prefs::get(cx).tone());
    assert_eq!(tone, SkinTone::Default, "the default tone stays");
}

#[gpui::test]
fn page_down_and_page_up_go_by_the_rows_in_view(cx: &mut TestAppContext) {
    let t = open(cx);
    key(t.cx, "down");
    let first = on(t.cx);
    assert_eq!(first, "GridCell \"thumbs up\"");
    key(t.cx, "pagedown");
    let below = on(t.cx);
    assert!(
        below.starts_with("GridCell ") && below != first,
        "a page down: {below}"
    );
    key(t.cx, "pageup");
    assert_eq!(on(t.cx), first, "and back up");
}

#[gpui::test]
fn space_picks_and_closes(cx: &mut TestAppContext) {
    let mut t = open(cx);
    typed(&mut t, &["down", "space"]);
    assert_eq!(*t.picked.borrow(), [("👍".to_owned(), false)]);
    assert!(!drawn(t.cx, "emoji-picker-layer"), "closed at once");
}

#[gpui::test]
fn shift_f10_and_a_right_click_list_a_cells_variants(cx: &mut TestAppContext) {
    let mut t = open(cx);
    typed(&mut t, &["down", "shift-f10"]);
    assert!(
        heard(t.cx, "ListBox", "Variants of thumbs up").is_some(),
        "Shift+F10 opens them"
    );
    key(t.cx, "escape");
    assert_eq!(on(t.cx), "GridCell \"thumbs up\"", "Esc closes them only");
    let cell = t.cx.debug_bounds("emoji-cell-0").expect("the first cell");
    t.cx.simulate_mouse_down(cell.center(), MouseButton::Right, Modifiers::none());
    t.cx.simulate_mouse_up(cell.center(), MouseButton::Right, Modifiers::none());
    assert!(
        heard(t.cx, "ListBox", "Variants of thumbs up").is_some(),
        "so does a right-click"
    );
    assert!(t.picked.borrow().is_empty());
}

#[gpui::test]
fn each_cell_is_described_by_its_category_said_on_crossing(cx: &mut TestAppContext) {
    let mut t = open(cx);
    key(t.cx, "down");
    assert_eq!(described(t.cx).as_deref(), Some("Frequently used"));
    assert_eq!(live(&mut t), None, "nothing said within the first");
    key(t.cx, "down");
    assert_eq!(on(t.cx), "GridCell \"grinning face\"");
    assert_eq!(described(t.cx).as_deref(), Some("Smileys and emotion"));
    assert_eq!(
        live(&mut t).as_deref(),
        Some("Smileys and emotion"),
        "crossing a heading says the category"
    );
}

/// The fill of the quad drawn exactly over `name`, if one is filled.
fn fill(cx: &mut VisualTestContext, name: &'static str) -> Option<gpui::Hsla> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let bounds = cx.debug_bounds(name)?;
    cx.update(|window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .filter(|q| {
                let b = &q.bounds;
                (b.origin.x.0 - f32::from(bounds.origin.x) * scale).abs() < 0.5
                    && (b.origin.y.0 - f32::from(bounds.origin.y) * scale).abs() < 0.5
                    && (b.size.width.0 - f32::from(bounds.size.width) * scale).abs() < 0.5
            })
            .filter_map(|q| q.background.as_solid())
            .find(|c| c.a > 0.0)
    })
}

#[gpui::test]
fn the_keyboards_cell_is_lit_for_the_keyboard_only_even_with_rings_always_shown(
    cx: &mut TestAppContext,
) {
    let t = open(cx);
    let hover = t.cx.update(|_, cx| cx.theme().colors.bg_hover);
    key(t.cx, "down");
    assert_eq!(
        fill(t.cx, "emoji-cell-0"),
        Some(hover),
        "the keyboard's cell"
    );
    t.cx.update(|_, cx| kizuna_ui_kit::a11y::set_focus_rings(true, cx));
    t.cx.simulate_mouse_move(point(px(790.), px(690.)), None, Modifiers::none());
    t.cx.run_until_parked();
    assert_ne!(
        fill(t.cx, "emoji-cell-0"),
        Some(hover),
        "the pointer moved: the ring may stay, the plate goes"
    );
}
