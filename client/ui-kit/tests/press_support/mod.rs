//! A fixture for the press core's window tests: a plate built the way every kit component is
//! (design rule 4), a bench of plates in each state, and input helpers.

#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    Bounds, HitboxBehavior, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext,
    VisualTestContext, canvas,
};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Layers, Looks, Paint, Press, Shadow, Status};
use kizuna_ui_kit::theme::{Mode, Preferences};

/// What each plate looked like when it last rendered.
pub type Seen = Rc<RefCell<Vec<(&'static str, Looks)>>>;
pub type Clicks = Rc<RefCell<Vec<&'static str>>>;

/// What the probe inside the first plate saw when it last painted: the text colour it
/// inherits (the plate's content in its current state), whether its own hitbox is hovered,
/// and where it is.
#[derive(Debug, Clone, Copy, Default)]
pub struct Probed {
    pub content: Option<Hsla>,
    pub hovered: bool,
    pub bounds: Bounds<Pixels>,
}

pub type Probe = Rc<Cell<Probed>>;

/// A fixture: a pressable plate with a label, toggleable and selectable.
#[derive(IntoElement)]
pub struct Plate {
    name: &'static str,
    size: Size,
    press: Press,
    seen: Seen,
    probe: Option<Probe>,
}

impl Plate {
    pub fn new(name: &'static str, seen: &Seen) -> Self {
        Self {
            name,
            size: Size::Default,
            press: Press::default(),
            seen: seen.clone(),
            probe: None,
        }
    }

    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self
    }

    pub fn focusable_when_disabled(mut self) -> Self {
        self.press = self.press.focusable_when_disabled(true);
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.press = self.press.busy(busy);
        self
    }

    pub fn probe(mut self, probe: &Probe) -> Self {
        self.probe = Some(probe.clone());
        self
    }
}

impl Disableable for Plate {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for Plate {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl Selectable for Plate {
    fn selected(mut self, selected: bool) -> Self {
        self.press = self.press.selected(selected);
        self
    }
}

impl Toggleable for Plate {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.press = self.press.toggle_state(state);
        self
    }
}

impl Sizable for Plate {
    fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

/// The plate's layers: each state has its own content colour, so the probe can tell them
/// apart.
pub fn layers(theme: &Theme, on: bool) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR
            .fill(c.bg_raised)
            .edge(c.border_strong)
            .content(c.text_secondary)
            .shadow(Shadow::Button),
        value: if on {
            Paint::CLEAR.fill(c.bg_selected).content(c.accent_text)
        } else {
            Paint::CLEAR
        },
        hover: Paint::CLEAR.fill(c.bg_hover).content(c.text_primary),
        pressed: Paint::CLEAR
            .fill(c.bg_pressed)
            .content(c.accent_text)
            .shadow(Shadow::Pressed),
        disabled: Paint::CLEAR
            .edge(c.border_subtle)
            .content(c.text_disabled)
            .shadow(Shadow::None),
    }
}

impl RenderOnce for Plate {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let on = self.press.toggled() != ToggleState::Off || self.press.is_selected();
        let layers = layers(theme, on);
        let status = if self.press.is_disabled() {
            Status::Disabled
        } else if self.press.is_busy() {
            Status::Busy
        } else {
            Status::Ready
        };
        self.seen
            .borrow_mut()
            .push((self.name, layers.resolve(status, theme)));
        let name = self.name;
        let probe = self.probe.map(|probe| {
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _| {
                    probe.set(Probed {
                        content: Some(window.text_style().color),
                        hovered: hitbox.is_hovered(window),
                        bounds,
                    });
                },
            )
            .flex_1()
            .h_full()
        });
        let el = div()
            .id(name)
            .debug_selector(move || name.to_string())
            .role(Role::Button)
            .aria_label(name)
            .flex()
            .h(self.size.control_height(theme))
            .border(theme.line.edge)
            .child(name)
            .children(probe);
        self.press.wire(el, &layers, window, cx)
    }
}

pub const NAMES: [&str; 6] = ["first", "locked", "last", "busy", "mixed", "item"];

/// Six plates: enabled (with the probe), disabled, enabled (and disabled on demand), busy, a
/// mixed toggle that is selected, and a disabled menu-like item that stays focusable.
pub struct Bench {
    pub focus: Vec<FocusHandle>,
    pub clicks: Clicks,
    pub seen: Seen,
    pub probe: Probe,
    pub disable_last: Rc<Cell<bool>>,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let plate = |i: usize| {
            let clicks = self.clicks.clone();
            let name = NAMES[i];
            Plate::new(name, &self.seen)
                .focusable(&self.focus[i])
                .on_click(move |_, _, _| clicks.borrow_mut().push(name))
        };
        div()
            .flex()
            .flex_col()
            .child(plate(0).probe(&self.probe))
            .child(plate(1).disabled(true))
            .child(plate(2).size(Size::Small).disabled(self.disable_last.get()))
            .child(plate(3).busy(true))
            .child(
                plate(4)
                    .toggle_state(ToggleState::Indeterminate)
                    .selected(true),
            )
            .child(plate(5).disabled(true).focusable_when_disabled())
    }
}

pub struct Opened<'a> {
    pub clicks: Clicks,
    pub seen: Seen,
    pub probe: Probe,
    pub focus: Vec<FocusHandle>,
    pub disable_last: Rc<Cell<bool>>,
    pub cx: &'a mut VisualTestContext,
}

pub fn open(cx: &mut TestAppContext) -> Opened<'_> {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(light, cx));
    let focus: Vec<FocusHandle> = cx.update(|cx| {
        NAMES
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect()
    });
    let bench = Bench {
        focus: focus.clone(),
        clicks: Clicks::default(),
        seen: Seen::default(),
        probe: Probe::default(),
        disable_last: Rc::default(),
    };
    let (clicks, seen, probe, disable_last) = (
        bench.clicks.clone(),
        bench.seen.clone(),
        bench.probe.clone(),
        bench.disable_last.clone(),
    );
    let (_, cx) = cx.add_window_view(move |_, _| bench);
    cx.run_until_parked();
    // The pointer starts at the window's corner, over the first plate: move it off the plates.
    let size = cx.update(|window, _| window.viewport_size());
    let away = gpui::point(size.width * 0.5, size.height * 0.9);
    cx.simulate_mouse_move(away, None, Modifiers::none());
    // GPUI notifies a hover change only against what an earlier move recorded, and no move
    // came before this one: draw again.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    Opened {
        clicks,
        seen,
        probe,
        focus,
        disable_last,
        cx,
    }
}

/// The looks `name` last rendered with.
pub fn looks(seen: &Seen, name: &str) -> Looks {
    seen.borrow()
        .iter()
        .rev()
        .find(|(n, _)| *n == name)
        .map(|(_, looks)| *looks)
        .unwrap_or_else(|| panic!("{name} rendered"))
}

pub fn center(cx: &mut VisualTestContext, name: &'static str) -> gpui::Point<Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
        .center()
}

pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = center(cx, name);
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn keystroke(cx: &mut VisualTestContext, key: &str) -> Keystroke {
    let os = cx.update(|_, cx| cx.platform_info().os);
    Keystroke::parse_with_os(key, os).unwrap_or_else(|e| panic!("{key}: {e}"))
}

pub fn key_down(cx: &mut VisualTestContext, key: &str) {
    let keystroke = keystroke(cx, key);
    cx.simulate_event(KeyDownEvent {
        keystroke,
        is_held: false,
        prefer_character_input: false,
    });
    cx.run_until_parked();
}

pub fn key_up(cx: &mut VisualTestContext, key: &str) {
    let keystroke = keystroke(cx, key);
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// A key pressed and let go.
pub fn key(cx: &mut VisualTestContext, key: &str) {
    key_down(cx, key);
    key_up(cx, key);
}

pub fn focus(cx: &mut VisualTestContext, handle: &FocusHandle) {
    cx.update(|window, cx| window.focus(handle, cx));
    cx.run_until_parked();
}

pub fn focused(cx: &mut VisualTestContext, focus: &[FocusHandle]) -> Option<&'static str> {
    cx.update(|window, _| focus.iter().position(|f| f.is_focused(window)))
        .map(|i| NAMES[i])
}

pub fn tab(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
}
