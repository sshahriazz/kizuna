//! A headless window holding K13's choices (docs/04 §9.2): two checkboxes (one mixed) and a
//! disabled one, a switch, a radio group with an unavailable option, a segmented control, tabs
//! with an unavailable tab, and a button after them. The bench keeps every value, as a screen
//! would; frames are delivered by hand (tests have no frame loop).

#![allow(dead_code)]

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent,
    Keystroke, Modifiers, ParentElement as _, Pixels, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px, size,
};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::choice::{checkbox, radio, radio_group, segment, segmented, switch, tab, tabs};
use kizuna_ui_kit::focus::window_keys;
use kizuna_ui_kit::theme::{Mode, Preferences};
use kizuna_ui_kit::traits::{Disableable as _, ToggleState, Toggleable as _};

/// The values the bench keeps.
#[derive(Clone, Default)]
pub struct Values {
    pub notify: Rc<Cell<ToggleState>>,
    pub all: Rc<Cell<ToggleState>>,
    pub off: Rc<Cell<ToggleState>>,
    pub wifi: Rc<Cell<bool>>,
    pub tone: Rc<Cell<Option<usize>>>,
    pub mode: Rc<Cell<Option<usize>>>,
    pub section: Rc<Cell<usize>>,
}

/// The Tab stops the bench makes itself, in order (the sets bring their own).
pub const STOPS: [&str; 4] = ["notify", "all", "wifi", "after"];

pub struct Bench {
    root: FocusHandle,
    pub focus: Vec<FocusHandle>,
    values: Values,
}

/// Sets `cell` and draws again, as a screen keeping the value would.
fn keep<T: Copy + 'static>(cell: &Rc<Cell<T>>) -> impl Fn(T, &mut Window, &mut gpui::App) + use<T> {
    let cell = Rc::clone(cell);
    move |value, window, _| {
        cell.set(value);
        window.refresh();
    }
}

/// As [`keep`], for a set's choice.
fn chosen(cell: &Rc<Cell<Option<usize>>>) -> impl Fn(usize, &mut Window, &mut gpui::App) + use<> {
    let cell = Rc::clone(cell);
    move |index, window, _| {
        cell.set(Some(index));
        window.refresh();
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (f, v) = (&self.focus, &self.values);
        window_keys(div().track_focus(&self.root))
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .child(
                checkbox("notify", "Notify me")
                    .toggle_state(v.notify.get())
                    .focusable(&f[0])
                    .on_toggle(keep(&v.notify)),
            )
            .child(
                checkbox("all", "Select all")
                    .toggle_state(v.all.get())
                    .focusable(&f[1])
                    .on_toggle(keep(&v.all)),
            )
            .child(
                checkbox("off", "Locked")
                    .toggle_state(v.off.get())
                    .disabled(true)
                    .on_toggle(keep(&v.off)),
            )
            .child(
                switch("wifi", "Sounds")
                    .toggle_state(v.wifi.get())
                    .focusable(&f[2])
                    .on_toggle(keep(&v.wifi)),
            )
            .child(
                radio_group("tone", "Notify me about")
                    .child(radio("All messages"))
                    .child(radio("Mentions only"))
                    .child(radio("Muted").disabled(true))
                    .child(radio("Nothing"))
                    .chosen(v.tone.get())
                    .on_change(chosen(&v.tone)),
            )
            .child(
                segmented("mode", "Mode")
                    .child(segment("Light"))
                    .child(segment("Dark"))
                    .child(segment("System"))
                    .chosen(v.mode.get())
                    .on_change(chosen(&v.mode)),
            )
            .child(
                div().w(px(480.)).child(
                    tabs("sections", "Channel sections")
                        .child(tab("Messages"))
                        .child(tab("Pinned").count(3))
                        .child(tab("Files").disabled(true))
                        .child(tab("Members"))
                        .selected(v.section.get())
                        .on_change(keep(&v.section)),
                ),
            )
            .child(button("after", "Done").focusable(&f[3]))
    }
}

pub struct Opened<'a> {
    pub cx: &'a mut VisualTestContext,
    pub focus: Vec<FocusHandle>,
    pub values: Values,
}

/// The bench in a light theme: notify off, select-all mixed, the first tone, the first mode,
/// the first tab.
pub fn open(cx: &mut TestAppContext) -> Opened<'_> {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let values = Values::default();
    values.all.set(ToggleState::Indeterminate);
    values.tone.set(Some(0));
    values.mode.set(Some(0));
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
            }
        }
    });
    cx.update(|window, _| window.set_window_title("Choices"));
    cx.simulate_resize(size(px(640.), px(640.)));
    cx.run_until_parked();
    // Move the pointer off the controls (it starts at the window's corner).
    cx.simulate_mouse_move(gpui::point(px(600.), px(620.)), None, Modifiers::none());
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

/// Tab, to the next stop.
pub fn tab_key(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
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

/// One frame `ms` after the last: the clock, the frame callbacks, the renders.
pub fn frame(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

/// Frames, 16 ms apart, until nothing has moved for a while (at most two seconds).
pub fn settle(cx: &mut VisualTestContext) {
    for _ in 0..125 {
        frame(cx, 16);
    }
}

/// The edge colour of the edged quad drawn exactly over `name`, if one is.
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

/// The label of the node holding focus.
pub fn on(cx: &mut VisualTestContext) -> Option<String> {
    let tree = snapshot(cx);
    tree.root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .find(|n| n.focused)
        .and_then(|n| n.label.clone())
}
