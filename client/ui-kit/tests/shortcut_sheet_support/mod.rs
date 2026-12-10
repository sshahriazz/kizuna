//! A headless window for the shortcut sheet's tests (docs/04 §9.9 *Shortcut sheet*): a page
//! with one button that opens it, and ⌘/ (Ctrl+/) answered on the window's root, the sheet in
//! its own slot. Everything is the kit's, used the way a window would.

#![allow(dead_code)]

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::focus;
use kizuna_ui_kit::overlay::{Sheet, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shortcut_sheet::{OnKeybindings, on_show, toggle};
use kizuna_ui_kit::shortcuts::actions::SHOW_SHORTCUTS;
use kizuna_ui_kit::theme::{self, Mode, Preferences};

pub struct Host {
    pub root: FocusHandle,
    pub trigger: FocusHandle,
    pub sheet: Slot<Sheet>,
    /// How many times the sheet's foot asked for Settings → Keybindings.
    pub keybindings: Rc<Cell<usize>>,
    on_keybindings: OnKeybindings,
}

impl Host {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        focus::name(&root, "host:root", cx);
        window.focus(&root, cx);
        let trigger = cx.focus_handle().tab_stop(true);
        focus::name(&trigger, "host:trigger", cx);
        let keybindings = Rc::new(Cell::new(0));
        let asked = Rc::clone(&keybindings);
        Self {
            sheet: Slot::new(&root),
            root,
            trigger,
            keybindings,
            on_keybindings: Rc::new(move |_: &mut Window, _: &mut App| asked.set(asked.get() + 1)),
        }
    }

    fn slot(&mut self) -> &mut Slot<Sheet> {
        &mut self.sheet
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let open = cx.listener(|h: &mut Self, _: &ClickEvent, window, cx| {
            let on_keybindings = Rc::clone(&h.on_keybindings);
            toggle(h, Self::slot, &on_keybindings, window, cx);
        });
        let row = div().p(theme.space.s4).child(
            button("trigger", "Keyboard shortcuts")
                .shortcut(SHOW_SHORTCUTS)
                .focusable(&self.trigger)
                .on_click(open),
        );
        let root = div()
            .id("host")
            .track_focus(&self.root)
            .relative()
            .size_full()
            .child(row);
        let root = on_show(root, Self::slot, Rc::clone(&self.on_keybindings), cx);
        focus::window_keys(root).children(self.sheet.render())
    }
}

/// A host in a headless 1000 × 600 window, light, motion zeroed unless `moving`; focus on its
/// button.
pub fn open(cx: &mut TestAppContext, moving: bool) -> (Entity<Host>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(!moving, cx);
    });
    let (host, cx) = cx.add_window_view(Host::new);
    cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(600.)));
    cx.run_until_parked();
    host.update_in(cx, |h, window, cx| window.focus(&h.trigger, cx));
    cx.run_until_parked();
    (host, cx)
}

/// Whether the sheet is open.
pub fn is_open(host: &Entity<Host>, cx: &mut VisualTestContext) -> bool {
    host.read_with(cx, |h, _| h.sheet.is_open())
}

/// Every node of the tree with `role`, in order.
pub fn all<'a>(tree: &'a Snapshot, role: &str) -> Vec<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .filter(|n| n.role == role)
        .collect()
}

/// The names of the nodes with `role`, in order.
pub fn names(tree: &Snapshot, role: &str) -> Vec<String> {
    all(tree, role)
        .into_iter()
        .map(|n| n.label.clone().unwrap_or_default())
        .collect()
}
