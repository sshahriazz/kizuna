//! A small fixture window for the overlay tests (moved from v1's Gallery): a scrolling page
//! with the triggers, a button behind the overlays, a side pane (the page and it are F6
//! regions), a cached region beside them, a raw wheel listener behind everything, and a slot
//! per overlay. Everything is the kit's overlay stack used the way a screen would.

#![allow(dead_code)]

#[path = "../focus_support/item.rs"]
mod item;
mod panel;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    DispatchPhase, Entity, KeyUpEvent, Keystroke, ScrollEvent, ScrollHandle, StyleRefinement,
    TestAppContext, VisualTestContext, canvas,
};
use kizuna_ui_kit::focus::{self, Regions};
use kizuna_ui_kit::overlay::{Kind, Place, Side, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::theme::{self, Mode, Preferences};

use item::Item;
pub use panel::{Panel, Seen, Spec};

/// The page's triggers, in Tab order. `Behind` counts presses and opens nothing.
pub const TRIGGERS: [&str; 6] = ["Popover", "Dialog", "Alert", "Toast", "Foreign", "Behind"];

pub struct Trigger {
    pub label: &'static str,
    /// `None` once it is gone (the row it was on scrolled away).
    pub focus: Option<FocusHandle>,
    /// Still there but not drawn (its row is out of a virtual list's window).
    pub drawn: bool,
    pub bounds: TriggerBounds,
}

/// A region beside the page that never changes: it must not redraw while an overlay moves.
pub struct Region {
    pub renders: Rc<Cell<usize>>,
}

impl Render for Region {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        div()
            .size_full()
            .bg(cx.theme().colors.bg_sidebar)
            .child("A region")
    }
}

pub struct Host {
    pub root: FocusHandle,
    pub triggers: Vec<Trigger>,
    pub page: ScrollHandle,
    pub behind: usize,
    pub popover: Slot<Panel>,
    pub dialog: Slot<Panel>,
    pub toast: Slot<Panel>,
    pub region: Entity<Region>,
    pub region_renders: Rc<Cell<usize>>,
    /// The page and the side pane, cycled with F6.
    pub regions: Regions,
    /// The side pane's one control, `"side:Button"`.
    pub side: FocusHandle,
    /// Wheel events that reached a raw listener behind everything (bubbling).
    pub raw_scrolls: Rc<Cell<usize>>,
    /// The last panel opened: its records.
    pub seen: Seen,
}

fn regions(host: &mut Host) -> &mut Regions {
    &mut host.regions
}

fn no_reveal(_: &mut Host, _: &'static str, _: &mut Window, _: &mut Context<Host>) {}

impl Host {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let region_renders = Rc::new(Cell::new(0));
        let renders = Rc::clone(&region_renders);
        Self {
            triggers: TRIGGERS
                .iter()
                .map(|label| Trigger {
                    label,
                    focus: Some(cx.focus_handle().tab_stop(true)),
                    drawn: true,
                    bounds: TriggerBounds::new(),
                })
                .collect(),
            page: ScrollHandle::new(),
            behind: 0,
            popover: Slot::new(&root),
            dialog: Slot::new(&root),
            toast: Slot::new(&root),
            region: cx.new(|_| Region { renders }),
            region_renders,
            regions: Regions::new(&["page", "side"], cx),
            side: cx.focus_handle().tab_stop(true),
            raw_scrolls: Rc::new(Cell::new(0)),
            seen: Seen::default(),
            root,
        }
    }

    pub fn trigger(&self, label: &str) -> &Trigger {
        self.triggers
            .iter()
            .find(|t| t.label == label)
            .expect("a trigger")
    }

    /// Opens the overlay `label` stands for; a popover at `at` if given.
    pub fn open(&mut self, label: &str, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.trigger(label).bounds.get();
        self.open_at(label, trigger, window, cx);
    }

    pub fn open_at(
        &mut self,
        label: &str,
        trigger: gpui::Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let below = Place::Attached {
            trigger,
            side: Side::Below,
        };
        let (name, kind, place, alert, foreign) = match label {
            "Popover" => ("popover", Kind::Popover, below, false, false),
            "Foreign" => ("foreign", Kind::Popover, below, false, true),
            "Dialog" => ("dialog", Kind::Dialog, Place::Centred, false, false),
            "Alert" => ("alert", Kind::Dialog, Place::Centred, true, false),
            "Toast" => ("toast", Kind::Toast, below, false, false),
            _ => {
                self.behind += 1;
                cx.notify();
                return;
            }
        };
        let spec = Spec {
            name,
            kind,
            place,
            alert,
            foreign,
        };
        self.seen = Seen::default();
        let seen = self.seen.clone();
        let slot: fn(&mut Self) -> &mut Slot<Panel> = match kind {
            Kind::Dialog => |h| &mut h.dialog,
            Kind::Toast => |h| &mut h.toast,
            _ => |h| &mut h.popover,
        };
        slot(self).open(
            kind,
            slot,
            move |_, cx| Panel::new(spec, seen, cx),
            window,
            cx,
        );
    }

    fn page(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = std::sync::Arc::clone(cx.theme());
        let triggers = self.triggers.iter().filter(|t| t.drawn).filter_map(|t| {
            let focus = t.focus.clone()?;
            let label = t.label;
            let item = Item::new("trigger", label, Role::Button, focus)
                .on_click(cx.listener(move |host, _, window, cx| host.open(label, window, cx)));
            Some(div().relative().child(item).child(t.bounds.track()))
        });
        let filler = (0..40).map(|i| {
            div()
                .h(theme.size.control)
                .child(SharedString::from(format!("Line {i}")))
        });
        div()
            .id("page")
            .debug_selector(|| "page".into())
            .track_focus(self.regions.container("page"))
            .flex()
            .flex_col()
            .gap(theme.space.s2)
            .w(theme.size.dialog_md)
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.page)
            .children(triggers)
            .children(filler)
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        focus::name(&self.root, "host:root", cx);
        let page = self.page(cx);
        let side = div()
            .track_focus(self.regions.container("side"))
            .flex_none()
            .p(cx.theme().space.s3)
            .child(Item::new(
                "side",
                "Button",
                Role::Button,
                self.side.clone(),
            ));
        let region = self
            .region
            .clone()
            .cached(StyleRefinement::default().size_full());
        // Painted first, so its listener is the last to hear a wheel event bubble: one that
        // gets here wasn't stopped by anything in front.
        let raw = Rc::clone(&self.raw_scrolls);
        let raw_listener = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |_: &ScrollEvent, phase, _, _| {
                    if phase == DispatchPhase::Bubble {
                        raw.set(raw.get() + 1);
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let root = div()
            .id("host")
            .relative()
            .track_focus(&self.root)
            .flex()
            .size_full();
        let root = focus::region_keys(root, regions, no_reveal, cx);
        focus::window_keys(root)
            .child(raw_listener)
            .child(page)
            .child(side)
            .child(region)
            .children(self.popover.render())
            .children(self.dialog.render())
            .children(self.toast.render())
    }
}

/// A host in a headless 1000 × 600 window, light, with motion zeroed or not.
pub fn open(cx: &mut TestAppContext, zeroed: bool) -> (Entity<Host>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(zeroed, cx);
    });
    let (host, cx) = cx.add_window_view(Host::new);
    cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(600.)));
    cx.run_until_parked();
    (host, cx)
}

/// The focus name of what has focus, or `"nothing"`.
pub fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        focus::focused_name(window, cx).map_or_else(|| "nothing".to_owned(), |n| n.to_string())
    })
}

/// Presses `keys` and returns what has focus.
pub fn press(cx: &mut VisualTestContext, keys: &str) -> String {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    focused(cx)
}

/// Presses `key` `n` times and records focus after each press.
pub fn walk(cx: &mut VisualTestContext, key: &str, n: usize) -> Vec<String> {
    (0..n).map(|_| press(cx, key)).collect()
}

/// Enter or Space: a control clicks on key-up, so send both halves.
pub fn activate(cx: &mut VisualTestContext, key: &str) {
    cx.simulate_keystrokes(key);
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).expect("a key GPUI knows");
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// Tabs from the root to the trigger `label` and opens it with Enter.
pub fn open_by_keyboard(cx: &mut VisualTestContext, label: &str) {
    let name = format!("trigger:{label}");
    for _ in 0..TRIGGERS.len() + 1 {
        if focused(cx) == name {
            activate(cx, "enter");
            return;
        }
        press(cx, "tab");
    }
    panic!("never reached {name}");
}

/// One frame `ms` after the last: the clock, the frame callbacks, the renders. Returns how
/// many callbacks ran (views that asked for a frame).
pub fn frame(cx: &mut VisualTestContext, ms: u64) -> usize {
    cx.executor().advance_clock(Duration::from_millis(ms));
    let ran = cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    ran
}

/// Frames 16 ms apart until nothing asks for one (at most two seconds).
pub fn settle(cx: &mut VisualTestContext) {
    for _ in 0..125 {
        if frame(cx, 16) == 0 {
            return;
        }
    }
    panic!("still asking for frames after two seconds");
}

/// A panel's drawn bounds, by its name.
pub fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Option<gpui::Bounds<Pixels>> {
    cx.debug_bounds(name)
}
