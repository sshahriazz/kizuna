//! A bench for the menu tests: a menu button ("Actions") opening a menu with a disabled item,
//! a submenu and a destructive item, a select ("Sort") with a disabled option, a button after
//! them and an icon button ("More") opening the same menu; what was chosen is recorded.

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext,
    point, px, size,
};
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::button::{Popup, button, icon_button};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{self, ListOption, Menu, MenuEntry, item, option, select, separator};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::theme::{self, Mode, Preferences};

/// What the bench's menus and select did, in order.
pub type Chosen = Rc<RefCell<Vec<String>>>;

pub struct Bench {
    pub root: FocusHandle,
    pub actions: FocusHandle,
    pub sort: FocusHandle,
    pub after: FocusHandle,
    pub more: FocusHandle,
    pub bounds: TriggerBounds,
    pub more_bounds: TriggerBounds,
    /// The trigger of the open menu: `"actions"` or `"more"`.
    pub from: &'static str,
    pub slot: Slot<Menu>,
    pub value: Option<usize>,
    pub chosen: Chosen,
}

fn record(chosen: &Chosen, what: &'static str) -> impl Fn(&mut Window, &mut App) + 'static {
    let chosen = Rc::clone(chosen);
    move |_, _| chosen.borrow_mut().push(what.to_owned())
}

/// The menu: Copy, Cut (disabled), Notifications ▸ (All, Mentions, Nothing), a separator,
/// Delete (destructive).
pub fn entries(chosen: &Chosen) -> Vec<MenuEntry> {
    let levels = [
        ("all", "All"),
        ("mentions", "Mentions"),
        ("nothing", "Nothing"),
    ]
    .map(|(id, label)| {
        item(id, label)
            .chosen(id == "mentions")
            .on_choose(record(chosen, id))
            .entry()
    });
    vec![
        item("copy", "Copy")
            .on_choose(record(chosen, "copy"))
            .entry(),
        item("cut", "Cut")
            .on_choose(record(chosen, "cut"))
            .disabled(true)
            .entry(),
        item("notifications", "Notifications")
            .submenu(levels)
            .entry(),
        separator(),
        item("delete", "Delete")
            .destructive()
            .on_choose(record(chosen, "delete"))
            .entry(),
    ]
}

/// The select's options: the last is disabled.
pub fn sorts() -> Vec<ListOption> {
    vec![
        option("Newest first"),
        option("Oldest first"),
        option("Most replies"),
        option("Most reactions").disabled(true),
    ]
}

impl Bench {
    /// Opens the menu under `from` (`"actions"` or `"more"`).
    pub fn open_menu(&mut self, from: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = if from == "more" {
            &self.more_bounds
        } else {
            &self.bounds
        };
        let place = menu::below(trigger.get());
        self.from = from;
        let entries = entries(&self.chosen);
        self.slot.open(
            Kind::Menu,
            |b: &mut Self| &mut b.slot,
            move |window, cx| Menu::new("Actions", entries, place, window, cx),
            window,
            cx,
        );
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = std::sync::Arc::clone(cx.theme());
        let open = self.slot.is_open().then_some(self.from);
        let (chosen, this) = (Rc::clone(&self.chosen), cx.weak_entity());
        let sort = select("sort", "Sort", sorts())
            .value(self.value)
            .focusable(&self.sort)
            .on_change(move |index, _, cx| {
                chosen.borrow_mut().push(format!("sort {index}"));
                this.update(cx, |b, cx| {
                    b.value = Some(index);
                    cx.notify();
                })
                .ok();
            });
        let root = div()
            .id("bench")
            .track_focus(&self.root)
            .flex()
            .flex_col()
            .gap(theme.space.s3)
            .p(theme.space.s3)
            .size_full()
            .child(
                div()
                    .relative()
                    .child(
                        button("actions", "Actions")
                            .popup(Popup::Menu)
                            .expanded(open == Some("actions"))
                            .focusable(&self.actions)
                            .on_click(cx.listener(|b, _, window, cx| {
                                b.open_menu("actions", window, cx);
                            })),
                    )
                    .child(self.bounds.track()),
            )
            .child(div().w(theme.layout.menu_list_width).child(sort))
            .child({
                // Records the pointer coming onto and leaving it, so a test can see whether
                // what is behind an open menu thinks it is hovered.
                let chosen = Rc::clone(&self.chosen);
                div()
                    .id("after-zone")
                    .on_hover(move |on, _, _| {
                        let what = if *on { "after hovered" } else { "after left" };
                        chosen.borrow_mut().push(what.to_owned());
                    })
                    .child(button("after", "After").focusable(&self.after))
            })
            .child(
                div()
                    .relative()
                    .child(
                        icon_button("more", Icon::Dots, "More")
                            .popup(Popup::Menu)
                            .expanded(open == Some("more"))
                            .focusable(&self.more)
                            .on_click(cx.listener(|b, _, window, cx| {
                                b.open_menu("more", window, cx);
                            })),
                    )
                    .child(self.more_bounds.track()),
            );
        focus::window_keys(root).children(self.slot.render())
    }
}

pub struct Opened<'a> {
    pub cx: &'a mut VisualTestContext,
    pub bench: Entity<Bench>,
    pub chosen: Chosen,
}

/// The bench in a light theme, motion zeroed or not.
pub fn open(cx: &mut TestAppContext, zeroed: bool) -> Opened<'_> {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(zeroed, cx);
    });
    let chosen = Chosen::default();
    let (bench, cx) = cx.add_window_view({
        let chosen = Rc::clone(&chosen);
        move |window, cx| {
            let root = cx.focus_handle();
            window.focus(&root, cx);
            Bench {
                slot: Slot::new(&root),
                root,
                actions: cx.focus_handle().tab_stop(true),
                sort: cx.focus_handle().tab_stop(true),
                after: cx.focus_handle().tab_stop(true),
                more: cx.focus_handle().tab_stop(true),
                bounds: TriggerBounds::new(),
                more_bounds: TriggerBounds::new(),
                from: "actions",
                value: Some(0),
                chosen,
            }
        }
    });
    cx.update(|window, _| window.set_window_title("Menus"));
    cx.simulate_resize(size(px(800.), px(600.)));
    cx.run_until_parked();
    cx.simulate_mouse_move(point(px(780.), px(580.)), None, Modifiers::none());
    cx.run_until_parked();
    Opened { cx, bench, chosen }
}

fn keystroke(cx: &mut VisualTestContext, key: &str) -> Keystroke {
    let os = cx.update(|_, cx| cx.platform_info().os);
    Keystroke::parse_with_os(key, os).unwrap_or_else(|e| panic!("{key}: {e}"))
}

/// A key pressed and let go (a press lands on key up). A letter carries its character, as
/// the platform's does (and GPUI's own `simulate_keystrokes`), so type-ahead hears it.
pub fn key(cx: &mut VisualTestContext, key: &str) {
    let keystroke = keystroke(cx, key).with_simulated_ime();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.run_until_parked();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

pub fn focus(cx: &mut VisualTestContext, handle: &FocusHandle) {
    cx.update(|window, cx| window.focus(handle, cx));
    cx.run_until_parked();
}

pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx
        .debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
        .center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

/// One frame `ms` after the last.
pub fn frame(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

/// The tree as a screen reader gets it.
pub fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// What holds focus, as a screen reader hears it: `MenuItem "Copy"`.
pub fn on(cx: &mut VisualTestContext) -> String {
    let tree = snapshot(cx);
    tree.root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .find(|n| n.focused)
        .map_or_else(
            || "nothing".to_owned(),
            |n| format!("{} \"{}\"", n.role, n.label.as_deref().unwrap_or_default()),
        )
}

/// The node with `role` and `label`, as a screen reader hears it.
pub fn heard(cx: &mut VisualTestContext, role: &str, label: &str) -> Option<String> {
    let tree = snapshot(cx);
    tree.root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .find(|n| n.role == role && n.label.as_deref() == Some(label))
        .map(kizuna_ui_kit::a11y::Node::describe)
}

/// The open menu or submenu is drawn.
pub fn drawn(cx: &mut VisualTestContext, panel: &'static str) -> bool {
    cx.debug_bounds(panel).is_some()
}
