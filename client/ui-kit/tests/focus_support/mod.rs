//! A small fixture window for the keyboard tests (moved from v1's Gallery): three F6 panes
//! (a header with a radio group, an index list, the content with buttons), a pane that
//! collapses, and a modal dialog. Everything is a kit focus piece used the way a screen would.

#![allow(dead_code)]

mod item;

use gpui::{Entity, KeyUpEvent, Keystroke, Subscription, TestAppContext, VisualTestContext};
use kizuna_ui_kit::focus::{self, Axis, FocusReturn, Regions, RovingList};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::theme::{Mode, Preferences};
use kizuna_ui_kit::{Dismiss, a11y};

use item::Item;

pub const HEADER: &str = "header";
pub const INDEX: &str = "index";
pub const CONTENT: &str = "content";
pub const MODES: [&str; 3] = ["System", "Light", "Dark"];
pub const SECTIONS: [&str; 6] = [
    "Colours",
    "Contrast",
    "Type",
    "Motion",
    "Icons",
    "Text and boxes",
];
/// The content's buttons; `Locked` is disabled.
pub const BUTTONS: [&str; 4] = ["Press", "Locked", "Play", "Open dialog"];

/// The modal: its container, its two buttons, and where focus goes back to.
pub struct Dialog {
    pub open: bool,
    container: FocusHandle,
    buttons: [FocusHandle; 2],
    back: FocusReturn,
}

pub struct Desk {
    /// The window's own focus, as a real window's main view has: GPUI sends keys to the
    /// window's root node alone while nothing has focus, so the desk's key handlers need it.
    root: FocusHandle,
    pub regions: Regions,
    pub modes: RovingList,
    pub mode: usize,
    pub sections: RovingList,
    /// How many of the sections the index draws (the rest went away).
    pub sections_shown: usize,
    pub opened: Option<usize>,
    buttons: Vec<FocusHandle>,
    pub presses: usize,
    pub plays: usize,
    /// A compact window: the index is collapsed, and shown as an overlay on demand.
    pub compact: bool,
    pub index_shown: bool,
    pub dialog: Dialog,
    _lost: Subscription,
}

impl Desk {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let lost = cx.on_focus_lost(window, |desk, window, cx| {
            // What had focus vanished: focus stays in its pane if that is still drawn, else it
            // goes to the main pane (§11.2).
            let near = window.focus_lost_restore_target(cx);
            desk.regions.recover(near.as_ref(), CONTENT, window, cx);
        });
        let root = cx.focus_handle();
        window.focus(&root, cx);
        Self {
            root,
            regions: Regions::new(&[HEADER, INDEX, CONTENT], cx),
            modes: RovingList::new(labels(&MODES[..]), true, cx),
            mode: 0,
            sections: RovingList::new(labels(&SECTIONS[..]), false, cx),
            sections_shown: SECTIONS.len(),
            opened: None,
            buttons: BUTTONS
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            presses: 0,
            plays: 0,
            compact: false,
            index_shown: false,
            dialog: Dialog {
                open: false,
                container: cx.focus_handle(),
                buttons: [
                    cx.focus_handle().tab_stop(true),
                    cx.focus_handle().tab_stop(true),
                ],
                back: FocusReturn::default(),
            },
            _lost: lost,
        }
    }

    /// Collapses (or restores) the index, as a narrow window would.
    pub fn set_compact(&mut self, compact: bool, cx: &mut Context<Self>) {
        self.compact = compact;
        self.index_shown = false;
        self.regions.set_revealable(INDEX, compact);
        cx.notify();
    }

    fn open_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog.back.capture(window, cx);
        self.dialog.open = true;
        window.focus(&self.dialog.buttons[0], cx);
        cx.notify();
    }

    fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog.open = false;
        if !self.dialog.back.restore(window, cx) {
            self.regions.focus(CONTENT, window, cx);
        }
        cx.notify();
    }

    fn dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.open {
            self.close_dialog(window, cx);
        } else if self.index_shown {
            self.index_shown = false;
            self.regions.focus(CONTENT, window, cx);
            cx.notify();
        }
    }

    fn header(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let items = MODES.iter().enumerate().map(|(i, mode)| {
            Item::new("radio", *mode, Role::RadioButton, self.modes.handle(i))
                .selected(i == self.mode)
                .on_click(cx.listener(move |desk, _, _, cx| {
                    desk.mode = i;
                    cx.notify();
                }))
        });
        let group = div()
            .id("modes")
            .role(Role::RadioGroup)
            .aria_label("Mode")
            .flex()
            .children(items);
        div()
            .track_focus(self.regions.container(HEADER))
            .child(focus::roving(group, Axis::Both, modes, choose_mode, cx))
    }

    fn index(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let items = SECTIONS
            .iter()
            .take(self.sections_shown)
            .enumerate()
            .map(|(i, section)| {
                Item::new("section", *section, Role::ListItem, self.sections.handle(i)).on_click(
                    cx.listener(move |desk, _, _, cx| {
                        desk.opened = Some(i);
                        cx.notify();
                    }),
                )
            });
        let list = div()
            .id("sections")
            .role(Role::List)
            .aria_label("Sections")
            .children(items);
        div()
            .track_focus(self.regions.container(INDEX))
            .child(focus::roving(
                list,
                Axis::Vertical,
                sections,
                no_preview,
                cx,
            ))
    }

    fn content(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = |i: usize| {
            Item::new("button", BUTTONS[i], Role::Button, self.buttons[i].clone())
                .disabled(BUTTONS[i] == "Locked")
        };
        div()
            .track_focus(self.regions.container(CONTENT))
            .child(button(0).on_click(cx.listener(|desk, _, _, cx| {
                desk.presses += 1;
                cx.notify();
            })))
            .child(button(1))
            .child(button(2).on_click(cx.listener(|desk, _, _, cx| {
                desk.plays += 1;
                cx.notify();
            })))
            .child(button(3).on_click(cx.listener(|desk, _, window, cx| {
                desk.open_dialog(window, cx);
            })))
    }

    fn close_clicked(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog(window, cx);
    }

    fn dialog(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let [ok, cancel] = self.dialog.buttons.clone();
        focus::modal_keys(
            div().id("dialog").role(Role::Dialog).aria_label("Dialog"),
            &self.dialog.container,
        )
        .child(
            Item::new("dialog", "OK", Role::Button, ok).on_click(cx.listener(Self::close_clicked)),
        )
        .child(
            Item::new("dialog", "Cancel", Role::Button, cancel)
                .on_click(cx.listener(Self::close_clicked)),
        )
    }
}

pub fn labels(labels: &[&str]) -> Vec<SharedString> {
    labels
        .iter()
        .map(|s| SharedString::from(s.to_string()))
        .collect()
}

fn modes(desk: &mut Desk) -> &mut RovingList {
    &mut desk.modes
}

fn sections(desk: &mut Desk) -> &mut RovingList {
    &mut desk.sections
}

fn regions(desk: &mut Desk) -> &mut Regions {
    &mut desk.regions
}

/// A radio group selects as the arrows move.
fn choose_mode(desk: &mut Desk, index: usize, _: &mut Window, _: &mut Context<Desk>) {
    desk.mode = index;
}

fn no_preview(_: &mut Desk, _: usize, _: &mut Window, _: &mut Context<Desk>) {}

/// F6 landed in the collapsed index: show it as an overlay.
fn reveal(desk: &mut Desk, _: &'static str, _: &mut Window, cx: &mut Context<Desk>) {
    desk.index_shown = true;
    cx.notify();
}

impl Render for Desk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.modes.sync(window);
        self.modes.select(self.mode);
        self.sections.sync(window);
        // The index's main control is its active item: F6 lands there the first time.
        let entry = self.sections.handle(self.sections.active());
        self.regions.set_entry(INDEX, &entry);
        let root = div()
            .id("desk")
            .track_focus(&self.root)
            .on_action(cx.listener(Self::dismiss));
        let root = focus::region_keys(root, regions, reveal, cx);
        let show_index = !self.compact || self.index_shown;
        let header = self.header(cx);
        let index = show_index.then(|| self.index(cx));
        let content = self.content(cx);
        let dialog = self.dialog.open.then(|| self.dialog(cx));
        focus::window_keys(root)
            .child(header)
            .children(index)
            .child(content)
            .children(dialog)
    }
}

/// A desk in a headless window, with the kit set up (light, so the theme is fixed).
pub fn open(cx: &mut TestAppContext) -> (Entity<Desk>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let (desk, cx) = cx.add_window_view(Desk::new);
    cx.run_until_parked();
    (desk, cx)
}

/// The focus name of what has focus, or `"nothing"`.
pub fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        focus::focused_name(window, cx).map_or_else(|| "nothing".to_owned(), |n| n.to_string())
    })
}

/// Presses `keys` (GPUI's syntax; `secondary-` is ⌘ on macOS) and returns what has focus.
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

/// The current region of the desk.
pub fn region(desk: &Entity<Desk>, cx: &mut VisualTestContext) -> Option<&'static str> {
    cx.update(|window, cx| desk.read(cx).regions.current(window, cx))
}

/// The text-size setting in effect, and the theme's.
pub fn text_scale(cx: &mut VisualTestContext) -> (f32, f32) {
    cx.update(|_, cx| (a11y::prefs(cx).text_scale(), cx.theme().text_scale()))
}
