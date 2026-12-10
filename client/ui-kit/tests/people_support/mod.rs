//! A headless window holding K18's people, marks and labels (docs/04 §9.5–§9.7): an avatar
//! with its presence, a presence mark on its own, your account's avatar button, a stack inside
//! a named group, rail tiles (a selected workspace with mentions, the DM tile), a tag and a
//! status, two filter chips (one with an emoji), a removable chip, and reaction chips (yours,
//! others', the add chip). The bench keeps every value, as a screen would; frames are
//! delivered by hand (tests have no frame loop).

#![allow(dead_code)]

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent,
    Keystroke, Modifiers, ParentElement as _, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestAppContext, VisualTestContext, Window, div,
    px, size,
};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::avatar::{
    Person, Presence, TileKind, avatar, avatar_button, avatar_stack, presence_mark, rail_tile,
};
use kizuna_ui_kit::badge::{coming_soon, status, tag};
use kizuna_ui_kit::button::Popup;
use kizuna_ui_kit::chip::{add_reaction_chip, filter_chip, reaction_chip, removable_chip};
use kizuna_ui_kit::focus::window_keys;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::theme::{Mode, Preferences, Tone};
use kizuna_ui_kit::traits::{Clickable as _, Selectable as _, ToggleState, Toggleable as _};

/// The values the bench keeps.
#[derive(Clone, Default)]
pub struct Values {
    /// The "Has file" filter.
    pub file: Rc<Cell<ToggleState>>,
    /// The "Bug" forum-tag filter.
    pub bug: Rc<Cell<ToggleState>>,
    /// Whether the party popper is yours.
    pub party: Rc<Cell<bool>>,
    /// Times Mei's chip was pressed (it removes her).
    pub removed: Rc<Cell<usize>>,
    /// Times the account button and the workspace tile were pressed.
    pub account: Rc<Cell<usize>>,
    pub workspace: Rc<Cell<usize>>,
}

/// The Tab stops the bench makes, in order.
pub const STOPS: [&str; 8] = [
    "account",
    "workspace",
    "dm",
    "file",
    "bug",
    "mei",
    "party",
    "add",
];

pub struct Bench {
    root: FocusHandle,
    pub focus: Vec<FocusHandle>,
    values: Values,
    mei: Person,
    you: Person,
}

/// Sets `cell` and draws again, as a screen keeping the value would.
fn keep<T: Copy + 'static>(cell: &Rc<Cell<T>>) -> impl Fn(T, &mut Window, &mut gpui::App) + use<T> {
    let cell = Rc::clone(cell);
    move |value, window, _| {
        cell.set(value);
        window.refresh();
    }
}

/// Counts a press in `cell`.
fn count(
    cell: &Rc<Cell<usize>>,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + use<> {
    let cell = Rc::clone(cell);
    move |_, window, _| {
        cell.set(cell.get() + 1);
        window.refresh();
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (f, v) = (&self.focus, &self.values);
        let party = Rc::clone(&v.party);
        let workspace = TileKind::Workspace(Person::new("ws-acme", "Acme Studio"));
        window_keys(div().track_focus(&self.root))
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .child(avatar("mei-avatar", &self.mei).presence(Presence::Online))
            .child(presence_mark(Presence::Idle).readable("away-mark"))
            .child(
                avatar_button("account", &self.you)
                    .presence(Presence::DoNotDisturb)
                    .label("Your account")
                    .popup(Popup::Menu)
                    .expanded(false)
                    .focusable(&f[0])
                    .on_click(count(&v.account)),
            )
            .child(
                div()
                    .id("members")
                    .role(Role::Group)
                    .aria_label(SharedString::new_static("Members, 12"))
                    .child(avatar_stack("stack", [&self.mei, &self.you], 12)),
            )
            .child(
                rail_tile("workspace", workspace)
                    .mentions(3)
                    .selected(true)
                    .focusable(&f[1])
                    .on_click(count(&v.workspace)),
            )
            .child(
                rail_tile("dm", TileKind::DirectMessages)
                    .mentions(2)
                    .focusable(&f[2]),
            )
            .child(tag("bot", "Bot"))
            .child(coming_soon("soon"))
            .child(status("active", Tone::Success, "Active"))
            .child(
                filter_chip("file", "Has file")
                    .icon(Icon::Paperclip)
                    .toggle_state(v.file.get())
                    .focusable(&f[3])
                    .on_toggle(keep(&v.file)),
            )
            .child(
                filter_chip("bug", "Bug")
                    .emoji("🐛")
                    .toggle_state(v.bug.get())
                    .focusable(&f[4])
                    .on_toggle(keep(&v.bug)),
            )
            .child(
                removable_chip("mei", "Mei Chen")
                    .face(&self.mei)
                    .focusable(&f[5])
                    .on_click(count(&v.removed)),
            )
            .child(
                reaction_chip(
                    "party",
                    "🎉",
                    "party popper",
                    1_203 + u32::from(party.get()),
                )
                .toggle_state(party.get())
                .description("Aiko, Mateo and you reacted with party popper")
                .focusable(&f[6])
                .on_toggle(move |value, window, _| {
                    party.set(value.is_on());
                    window.refresh();
                }),
            )
            .child(reaction_chip("eyes", "👀", "eyes", 2))
            .child(
                add_reaction_chip("add")
                    .focusable(&f[7])
                    .on_click(|_, _, _| {}),
            )
    }
}

pub struct Opened<'a> {
    pub cx: &'a mut VisualTestContext,
    pub focus: Vec<FocusHandle>,
    pub values: Values,
}

/// The bench in a light theme: "Has file" off, "Bug" on, the party popper not yours.
pub fn open(cx: &mut TestAppContext) -> Opened<'_> {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let values = Values::default();
    values.bug.set(ToggleState::On);
    let (view, cx) = cx.add_window_view({
        let values = values.clone();
        move |window, cx| {
            let root = cx.focus_handle();
            window.focus(&root, cx);
            Bench {
                root,
                focus: STOPS
                    .iter()
                    .map(|_| cx.focus_handle().tab_stop(true))
                    .collect(),
                values,
                mei: Person::new("acc-mei", "Mei Chen"),
                you: Person::new("acc-you", "Yuki Hayashi").you(),
            }
        }
    });
    cx.update(|window, _| window.set_window_title("People"));
    cx.simulate_resize(size(px(640.), px(900.)));
    cx.run_until_parked();
    // Move the pointer off the controls (it starts at the window's corner).
    cx.simulate_mouse_move(gpui::point(px(600.), px(880.)), None, Modifiers::none());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let focus = cx.update(|_, cx| view.read(cx).focus.clone());
    Opened { cx, focus, values }
}

/// A key pressed and let go (a press lands on key up).
pub fn key(cx: &mut VisualTestContext, key: &str) {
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

pub fn focus(cx: &mut VisualTestContext, handle: &FocusHandle) {
    cx.update(|window, cx| window.focus(handle, cx));
    cx.run_until_parked();
}

pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

/// Where `name` was last drawn.
pub fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
}

/// The window's accessibility tree, as a screen reader hears it now.
pub fn snapshot(cx: &mut VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

/// The node with `role` and `label`.
pub fn find<'a>(tree: &'a Snapshot, role: &str, label: &str) -> Option<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
}
