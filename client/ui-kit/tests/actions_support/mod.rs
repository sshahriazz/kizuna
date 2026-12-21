//! A headless window holding K12's components (docs/04 §9.1): buttons in each state, a toggle,
//! an icon button with a shortcut, a link that opens the browser, a link standing alone (no
//! Tab stop of its own), and a floating toolbar with a disabled tool. Every press is recorded by name.

#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent,
    Keystroke, Modifiers, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::focus::window_keys;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::link::link;
use kizuna_ui_kit::shortcuts::actions::SHOW_SHORTCUTS;
use kizuna_ui_kit::theme::{Mode, Preferences};
use kizuna_ui_kit::toolbar::toolbar;
use kizuna_ui_kit::traits::{Clickable as _, Disableable as _, Toggleable as _};

pub type Clicks = Rc<RefCell<Vec<&'static str>>>;

/// The Tab stops, in order.
pub const STOPS: [&str; 6] = ["save", "off", "busy", "members", "close", "guide"];

pub struct Bench {
    root: FocusHandle,
    pub focus: Vec<FocusHandle>,
    clicks: Clicks,
    busy: Rc<Cell<bool>>,
    members: Rc<Cell<bool>>,
}

/// Records `name` when pressed.
fn record(
    clicks: &Clicks,
    name: &'static str,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + use<> {
    let clicks = Rc::clone(clicks);
    move |_, _, _| clicks.borrow_mut().push(name)
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let f = &self.focus;
        let c = &self.clicks;
        let members = Rc::clone(&self.members);
        let format = toolbar("format", "Format")
            .tool(icon_button("bold", Icon::Pencil, "Edit").on_click(record(c, "edit")))
            .tool(icon_button("copy", Icon::Copy, "Copy").on_click(record(c, "copy")))
            .tool(
                icon_button("delete", Icon::Trash, "Delete")
                    .disabled(true)
                    .on_click(record(c, "delete")),
            );
        window_keys(div().track_focus(&self.root))
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                button("save", "Save")
                    .focusable(&f[0])
                    .on_click(record(c, "save")),
            )
            .child(
                button("off", "Delete channel")
                    .variant(ButtonStyle::Danger)
                    .disabled(true)
                    .focusable(&f[1])
                    .on_click(record(c, "off")),
            )
            .child(
                button("busy", "Send invite")
                    .variant(ButtonStyle::Primary)
                    .loading(self.busy.get())
                    .focusable(&f[2])
                    .on_click(record(c, "busy")),
            )
            .child(
                button("members", "Members")
                    .variant(ButtonStyle::Ghost)
                    .icon(Icon::Users)
                    .toggle_state(self.members.get())
                    .focusable(&f[3])
                    .on_click(move |_, window, _| {
                        members.set(!members.get());
                        window.refresh();
                    }),
            )
            .child(
                icon_button("close", Icon::Keyboard, "Keyboard shortcuts")
                    .shortcut(SHOW_SHORTCUTS)
                    .focusable(&f[4])
                    .on_click(record(c, "close")),
            )
            .child(
                link("guide", "Read the guide")
                    .external(true)
                    .focusable(&f[5])
                    .on_click(record(c, "guide")),
            )
            .child(
                link("profile", "View full profile")
                    .standalone(true)
                    .on_click(record(c, "profile")),
            )
            .child(format)
    }
}

pub struct Opened<'a> {
    pub cx: &'a mut VisualTestContext,
    pub focus: Vec<FocusHandle>,
    pub clicks: Clicks,
    pub busy: Rc<Cell<bool>>,
    pub members: Rc<Cell<bool>>,
}

/// The bench in a light theme, with `busy` as the loading button starts.
pub fn open(cx: &mut TestAppContext, busy: bool) -> Opened<'_> {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let clicks = Clicks::default();
    let busy = Rc::new(Cell::new(busy));
    let members = Rc::new(Cell::new(true));
    let (view, cx) = cx.add_window_view({
        let (clicks, busy, members) = (Rc::clone(&clicks), Rc::clone(&busy), Rc::clone(&members));
        move |window, cx| {
            let root = cx.focus_handle();
            window.focus(&root, cx);
            Bench {
                root,
                focus: STOPS
                    .iter()
                    .map(|_| cx.focus_handle().tab_stop(true))
                    .collect(),
                clicks,
                busy,
                members,
            }
        }
    });
    cx.update(|window, _| window.set_window_title("Actions"));
    cx.simulate_resize(size(px(640.), px(640.)));
    cx.run_until_parked();
    // Move the pointer off the controls (it starts at the window's corner).
    cx.simulate_mouse_move(gpui::point(px(600.), px(620.)), None, Modifiers::none());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let focus = cx.update(|_, cx| view.read(cx).focus.clone());
    Opened {
        cx,
        focus,
        clicks,
        busy,
        members,
    }
}

fn keystroke(cx: &mut VisualTestContext, key: &str) -> Keystroke {
    let os = cx.update(|_, cx| cx.platform_info().os);
    Keystroke::parse_with_os(key, os).unwrap_or_else(|e| panic!("{key}: {e}"))
}

/// A key pressed and let go (a press lands on key up).
pub fn key(cx: &mut VisualTestContext, key: &str) {
    let keystroke = keystroke(cx, key);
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

/// The Tab stop holding focus, by name.
pub fn focused(t: &mut Opened<'_>) -> Option<&'static str> {
    let focus = t.focus.clone();
    t.cx.update(|window, _| focus.iter().position(|f| f.is_focused(window)))
        .map(|i| STOPS[i])
}

pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx
        .debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
        .center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

/// The edge colour of the edged quad drawn exactly over `name`, if one is (a fill-only quad
/// may share its bounds).
pub fn edge(cx: &mut VisualTestContext, name: &'static str) -> Option<gpui::Hsla> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let bounds = cx.debug_bounds(name)?;
    cx.update(|window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .find(|quad| {
                let b = &quad.bounds;
                quad.border_color.a > 0.0
                    && (b.origin.x.0 - f32::from(bounds.origin.x) * scale).abs() < 0.5
                    && (b.origin.y.0 - f32::from(bounds.origin.y) * scale).abs() < 0.5
                    && (b.size.width.0 - f32::from(bounds.size.width) * scale).abs() < 0.5
            })
            .map(|quad| quad.border_color)
    })
}

/// How many underlines are painted inside `name`'s bounds.
pub fn underlines(cx: &mut VisualTestContext, name: &'static str) -> usize {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let bounds = cx
        .debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"));
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let (top, bottom) = (
            f32::from(bounds.top()) * scale,
            f32::from(bounds.bottom()) * scale,
        );
        let (left, right) = (
            f32::from(bounds.left()) * scale,
            f32::from(bounds.right()) * scale,
        );
        window
            .painted_underlines()
            .into_iter()
            .filter(|u| {
                let b = &u.bounds;
                b.origin.y.0 >= top - 0.5
                    && b.origin.y.0 <= bottom + 0.5
                    && b.origin.x.0 >= left - 0.5
                    && b.origin.x.0 <= right + 0.5
            })
            .count()
    })
}
