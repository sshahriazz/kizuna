//! A long menu of actions (docs/04 §9.9 "Menu"): opened as a context menu (at the pointer, or
//! on a row from the keyboard) it stands as tall as the window allows, less
//! `overlay-window-margin` above and below, and shows whole in a normal window; its rows scroll
//! only in a window too short for them. A dropdown stays within `layout-menu-max-height`.

use gpui::{
    Bounds, Context, Entity, IntoElement, ParentElement as _, Pixels, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::menu::{self, Menu, MenuEntry, item};
use kizuna_ui_kit::overlay::{Kind, Place, Slot};
use kizuna_ui_kit::theme::{self, Mode, Preferences};

/// Items in the long menu: taller than `layout-menu-max-height`.
const ITEMS: usize = 16;

struct Bench {
    slot: Slot<Menu>,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.slot.render())
    }
}

fn entries() -> Vec<MenuEntry> {
    (0..ITEMS)
        .map(|i| item(format!("item-{i}"), format!("Action {i}")).entry())
        .collect()
}

/// The bench in a window `height` tall, motion zeroed.
fn bench(cx: &mut TestAppContext, height: f32) -> (Entity<Bench>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        Bench {
            slot: Slot::new(&root),
        }
    });
    cx.simulate_resize(size(px(800.), px(height)));
    cx.run_until_parked();
    (view, cx)
}

/// Opens the long menu at `place`, a context menu or not.
fn open(view: &Entity<Bench>, cx: &mut VisualTestContext, place: Place, context: bool) {
    view.update_in(cx, |b, window, cx| {
        b.slot.open(
            Kind::Menu,
            |b: &mut Bench| &mut b.slot,
            move |window, cx| {
                let menu = Menu::new("Message actions", entries(), place, window, cx);
                if context { menu.context() } else { menu }
            },
            window,
            cx,
        );
    });
    cx.run_until_parked();
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

/// Whether every item shows inside the menu's panel (nothing to scroll to).
fn shows_whole(cx: &mut VisualTestContext) -> bool {
    let panel = bounds(cx, "menu-panel");
    let first = bounds(cx, "item-0");
    let last = bounds(cx, "item-15");
    first.top() >= panel.top() && last.bottom() <= panel.bottom()
}

fn max_height(view: &Entity<Bench>, cx: &mut VisualTestContext) -> Pixels {
    view.update(cx, |_, cx| cx.theme().layout.menu_max_height)
}

#[gpui::test]
fn a_context_menu_at_the_pointer_shows_whole_in_a_normal_window(cx: &mut TestAppContext) {
    let (view, cx) = bench(cx, 800.0);
    open(
        &view,
        cx,
        menu::at_pointer(point(px(200.), px(400.))),
        false,
    );
    let panel = bounds(cx, "menu-panel");
    assert!(
        panel.size.height > max_height(&view, cx),
        "taller than a dropdown: {panel:?}"
    );
    assert!(shows_whole(cx), "no rows below the fold");
    assert!(
        panel.top() >= px(0.) && panel.bottom() <= px(800.),
        "inside the window: {panel:?}"
    );
}

#[gpui::test]
fn a_context_menu_from_the_keyboard_shows_whole_too(cx: &mut TestAppContext) {
    let (view, cx) = bench(cx, 800.0);
    let row = Bounds::new(point(px(100.), px(120.)), size(px(400.), px(40.)));
    open(&view, cx, menu::below(row), true);
    assert!(shows_whole(cx));
}

#[gpui::test]
fn a_context_menu_in_a_very_short_window_still_scrolls(cx: &mut TestAppContext) {
    let (view, cx) = bench(cx, 240.0);
    open(
        &view,
        cx,
        menu::at_pointer(point(px(200.), px(100.))),
        false,
    );
    let panel = bounds(cx, "menu-panel");
    assert!(!shows_whole(cx), "its rows scroll");
    let margin = view.update(cx, |_, cx| cx.theme().layout.overlay_window_margin);
    assert!(
        panel.top() >= margin - px(1.) && panel.bottom() <= px(240.) - margin + px(1.),
        "within the window's margin: {panel:?}"
    );
}

#[gpui::test]
fn a_dropdown_keeps_the_menu_height(cx: &mut TestAppContext) {
    let (view, cx) = bench(cx, 800.0);
    let trigger = Bounds::new(point(px(100.), px(40.)), size(px(120.), px(32.)));
    open(&view, cx, menu::below(trigger), false);
    let panel = bounds(cx, "menu-panel");
    assert!(
        panel.size.height <= max_height(&view, cx) + px(4.), // and its edge
        "within layout-menu-max-height: {panel:?}"
    );
    assert!(!shows_whole(cx), "its rows scroll");
}
