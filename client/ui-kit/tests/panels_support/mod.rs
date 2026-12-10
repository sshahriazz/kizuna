//! A headless window for the overlay components' tests (docs/04 §9.9): a row of controls (two
//! icon buttons and a button with keys, which have tooltips; triggers for a popover, a dialog,
//! an alert dialog and a sheet), a slot for each, and the window's toaster. Everything is the
//! kit's components used the way a screen would.

#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Bounds, Entity, KeyUpEvent, Keystroke, Modifiers, Point, TestAppContext, VisualTestContext,
};
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::overlay::{
    Dialog, Kind, Outcome, Popover, Sheet, Side, Slot, Toast, ToastId, Toaster, TriggerBounds,
    dialog_action,
};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shortcuts::actions::SHOW_SHORTCUTS;
use kizuna_ui_kit::theme::{self, Mode, Preferences};

/// The row's controls, in Tab order, by their focus names (`host:<name>`). The icon buttons and
/// the button with keys have these as element ids; the triggers are `open-<name>` (the panels'
/// own ids are their names).
pub const CONTROLS: [&str; 7] = [
    "members",
    "pin",
    "shortcuts",
    "popover",
    "dialog",
    "alert",
    "sheet",
];

pub struct Host {
    pub root: FocusHandle,
    pub controls: Vec<FocusHandle>,
    /// Where the popover's trigger was drawn.
    pub popover_at: TriggerBounds,
    pub popover: Slot<Popover>,
    pub dialog: Slot<Dialog>,
    pub sheet: Slot<Sheet>,
    pub toaster: Entity<Toaster>,
    /// What the dialogs' actions did, in order.
    pub answers: Rc<RefCell<Vec<&'static str>>>,
    /// The alert's confirming action answers busy (its owner finishes it later).
    pub busy: Rc<Cell<bool>>,
    /// The popover's two buttons (`popover:copy`, `popover:open`).
    popover_buttons: [FocusHandle; 2],
}

impl Host {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        focus::name(&root, "host:root", cx);
        window.focus(&root, cx);
        let controls = CONTROLS
            .iter()
            .map(|id| {
                let handle = cx.focus_handle().tab_stop(true);
                focus::name(&handle, format!("host:{id}"), cx);
                handle
            })
            .collect();
        let popover_buttons = ["popover:copy", "popover:open"].map(|name| {
            let handle = cx.focus_handle().tab_stop(true);
            focus::name(&handle, name, cx);
            handle
        });
        let toaster = cx.new(|cx| Toaster::new(&root, cx));
        Self {
            controls,
            popover_at: TriggerBounds::new(),
            popover: Slot::new(&root),
            dialog: Slot::new(&root),
            sheet: Slot::new(&root),
            toaster,
            answers: Rc::new(RefCell::new(Vec::new())),
            busy: Rc::new(Cell::new(false)),
            popover_buttons,
            root,
        }
    }

    /// Opens what the control `id` opens.
    pub fn open(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "popover" => self.open_popover(window, cx),
            "dialog" => self.open_dialog(false, window, cx),
            "alert" => self.open_dialog(true, window, cx),
            "sheet" => self.open_sheet(window, cx),
            _ => {}
        }
    }

    /// Shows `toast` in the window's corner.
    pub fn push(&mut self, toast: Toast, cx: &mut Context<Self>) -> ToastId {
        self.toaster.update(cx, |t, cx| t.push(toast, cx))
    }

    fn open_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.popover_at.get();
        let [copy, open] = self.popover_buttons.clone();
        let first = copy.clone();
        self.popover.open(
            Kind::Popover,
            |h: &mut Self| &mut h.popover,
            move |_, cx| {
                let content = move |_: &mut Window, _: &mut App| {
                    div()
                        .flex()
                        .child(button("popover-copy", "Copy link").focusable(&copy))
                        .child(
                            button("popover-open", "Open")
                                .variant(ButtonStyle::Primary)
                                .focusable(&open),
                        )
                        .into_any_element()
                };
                Popover::new("Link", trigger, Side::Below, content, cx).focus_first(&first)
            },
            window,
            cx,
        );
    }

    fn open_dialog(&mut self, alert: bool, window: &mut Window, cx: &mut Context<Self>) {
        let answers = Rc::clone(&self.answers);
        let busy = Rc::clone(&self.busy);
        self.dialog.open(
            Kind::Dialog,
            |h: &mut Self| &mut h.dialog,
            move |_, cx| {
                let said = |what: &'static str| {
                    let (answers, busy) = (Rc::clone(&answers), Rc::clone(&busy));
                    move |_: &mut Window, _: &mut App| {
                        answers.borrow_mut().push(what);
                        if what == "leave" && busy.get() {
                            Outcome::Busy
                        } else {
                            Outcome::Close
                        }
                    }
                };
                if alert {
                    Dialog::new("Leave Design Club?", cx)
                        .alert()
                        .body(|_, _| div().child("You'll lose its channels.").into_any_element())
                        .actions(
                            [
                                dialog_action("alert-cancel", "Cancel")
                                    .safe()
                                    .on_press(said("cancel")),
                                dialog_action("alert-leave", "Leave workspace")
                                    .variant(ButtonStyle::Danger)
                                    .on_press(said("leave")),
                            ],
                            cx,
                        )
                } else {
                    Dialog::new("Channel guidelines", cx)
                        .body(|_, _| div().child("Be kind.").into_any_element())
                        .actions(
                            [
                                dialog_action("dialog-later", "Not now")
                                    .safe()
                                    .on_press(said("later")),
                                dialog_action("dialog-accept", "Accept")
                                    .variant(ButtonStyle::Primary)
                                    .on_press(said("accept")),
                            ],
                            cx,
                        )
                }
            },
            window,
            cx,
        );
    }

    fn open_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet.open(
            Kind::Sheet,
            |h: &mut Self| &mut h.sheet,
            |_, cx| {
                Sheet::new(
                    "Notifications",
                    |_, _| div().child("Desktop").into_any_element(),
                    cx,
                )
            },
            window,
            cx,
        );
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let opens = |id: &'static str| {
            cx.listener(move |h: &mut Self, _: &ClickEvent, window, cx| h.open(id, window, cx))
        };
        let c = &self.controls;
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme.space.s3)
            .p(theme.space.s4)
            .child(icon_button("members", Icon::Users, "Members").focusable(&c[0]))
            .child(icon_button("pin", Icon::Pin, "Pin message").focusable(&c[1]))
            .child(
                button("shortcuts", "Keyboard shortcuts")
                    .variant(ButtonStyle::Ghost)
                    .shortcut(SHOW_SHORTCUTS)
                    .focusable(&c[2]),
            )
            .child(
                div()
                    .relative()
                    .child(
                        button("open-popover", "Link details")
                            .focusable(&c[3])
                            .on_click(opens("popover")),
                    )
                    .child(self.popover_at.track()),
            )
            .child(
                button("open-dialog", "Channel guidelines")
                    .focusable(&c[4])
                    .on_click(opens("dialog")),
            )
            .child(
                button("open-alert", "Leave workspace…")
                    .focusable(&c[5])
                    .on_click(opens("alert")),
            )
            .child(
                button("open-sheet", "Notification settings")
                    .focusable(&c[6])
                    .on_click(opens("sheet")),
            );
        let root = div()
            .id("host")
            .track_focus(&self.root)
            .relative()
            .size_full()
            .child(row);
        focus::window_keys(root)
            .children(self.popover.render())
            .children(self.dialog.render())
            .children(self.sheet.render())
            .child(Toaster::layer(&self.toaster))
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

/// Tabs from where focus is to the control `id` and presses it with Enter.
pub fn open_by_keyboard(cx: &mut VisualTestContext, id: &str) {
    let name = format!("host:{id}");
    for _ in 0..CONTROLS.len() + 4 {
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

pub fn ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).expect("a short duration")
}

/// Where the element `selector` was drawn last frame.
pub fn bounds(cx: &mut VisualTestContext, selector: &str) -> Option<Bounds<Pixels>> {
    let selector: &'static str = Box::leak(selector.to_owned().into_boxed_str());
    cx.debug_bounds(selector)
}

/// The tooltip showing (or fading), where it was drawn.
pub fn tooltip(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    bounds(cx, "tooltip")
}

/// Moves the pointer to `at`.
pub fn point_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
}

/// Moves the pointer onto the middle of the element `selector`.
pub fn hover(cx: &mut VisualTestContext, selector: &str) {
    let at = bounds(cx, selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
        .center();
    point_at(cx, at);
}

/// Moves the pointer to the window's middle left, over nothing but the page.
pub fn hover_nothing(cx: &mut VisualTestContext) {
    point_at(cx, gpui::point(gpui::px(8.), gpui::px(300.)));
}

/// Whether `a` and `b` overlap across.
pub fn overlap_across(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    a.left() < b.right() && b.left() < a.right()
}

/// The window's accessibility tree, as a screen reader would get it.
pub fn a11y(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx.update(|window, _| window.debug_a11y_tree_json());
    let json = json.unwrap_or_else(|| panic!("an accessibility tree"));
    Snapshot::parse(&json).unwrap_or_else(|e| panic!("a tree GPUI wrote: {e:?}"))
}
