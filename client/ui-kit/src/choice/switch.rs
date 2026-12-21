//! The switch (docs/04 §9.2): for a setting that applies at once (anything that waits for a
//! Save is a checkbox).
//!
//! A `size-switch` track (36 × 22, round, a `line-control` edge) holds a 16 px knob 3 px inside
//! it. Off: the track `bg-sunken` with a `border-control` edge, the knob `border-control`. On:
//! the track `accent-solid`, the knob `text-on-accent`. Hover, pressed and the keyboard ring
//! show on the track (§10.3). Its label is `body`, `space-2` after it; in a setting row the row
//! shows the label instead ([`Switch::label_shown`]), and the switch is still named by it.
//!
//! Toggled (§7.3 row 42), the knob slides across on `spring-snug` and the track's colour
//! changes over `duration-small`: only on a value change, never on first appearance. Toggled
//! back mid-way, the knob turns back from where it is with its speed (§7.1 rule 6). Under
//! reduce motion both are at their end at once.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::checkbox::label_row;
use super::{OnToggle, style};
use crate::motion::choreography::{self, Sprung};
use crate::motion::{Cost, Spring, Transition};
use crate::press::{self, Held, Press, Status};
use crate::traits::{Clickable as _, Disableable, ToggleState, Toggleable};
use crate::{ActiveTheme as _, Theme};

/// A switch. Build it with [`switch`].
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    label: SharedString,
    label_shown: bool,
    focus: Option<FocusHandle>,
    on_toggle: Option<OnToggle>,
    press: Press,
    held: Option<Held>,
}

/// A switch that is off, labelled `label` (the setting: "Show link previews"), with element
/// `id`. Give it its value with [`Toggleable::toggle_state`], a Tab stop with
/// [`Switch::focusable`] and what a press does with [`Switch::on_toggle`].
#[must_use]
pub fn switch(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Switch {
    Switch {
        id: id.into(),
        label: label.into(),
        label_shown: true,
        focus: None,
        on_toggle: None,
        press: Press::default(),
        held: None,
    }
}

impl Switch {
    /// A Tab stop through `focus`, its track ringed while focus came from the keyboard.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self.press = self.press.focusable(focus);
        self
    }

    /// Hears the value a press asks for (on turns off, off turns on). The caller keeps it.
    #[must_use]
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(move |state: ToggleState, window, cx| {
            f(state.is_on(), window, cx);
        }));
        self
    }

    /// Whether its label is drawn after it (the default). A setting row draws the label on the
    /// left and the switch at its end: there the switch shows none, and is still named by it.
    #[must_use]
    pub const fn label_shown(mut self, shown: bool) -> Self {
        self.label_shown = shown;
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }
}

impl Disableable for Switch {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Toggleable for Switch {
    /// On or off (a mixed switch is off).
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        let on = state.into().is_on();
        self.press = self.press.toggle_state(on);
        self
    }
}

/// A switch's motion, kept beside it: the knob's travel (0 off … 1 on) and the track's colour.
struct KnobMotion {
    knob: Spring,
    colour: Transition<f32>,
}

/// Where the knob and the track's colour of switch `id` stand now, each 0 (off) … 1 (on),
/// asking the view being drawn for frames while they move.
fn travel(id: &ElementId, on: bool, window: &mut Window, cx: &mut App) -> (f32, f32) {
    let key = ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static("knob"));
    let state: Entity<KnobMotion> = window.use_keyed_state(key, cx, |_, _| KnobMotion {
        knob: Spring::new(),
        colour: Transition::new(),
    });
    let (knob, colour) = {
        let motion = state.read(cx);
        (motion.knob.clone(), motion.colour.clone())
    };
    let theme = Arc::clone(cx.theme());
    let mut spring = choreography::sprung(&theme.motion, Sprung::SwitchKnob);
    // The spring runs from 0 to 1: its tolerance is a quarter pixel of the knob's travel.
    spring.epsilon /= distance(&theme).as_f32().max(f32::EPSILON);
    let target = if on { 1.0 } else { 0.0 };
    let at: f32 = knob.sample(target, &spring, window, cx);
    // The colour rides on the knob's booking (one Region slot for the switch, §7.4).
    let recolour = choreography::recolour(&theme.motion, Cost::Rides);
    let tint = colour.sample(target, &recolour, window, cx).value;
    (at.clamp(0.0, 1.0), tint)
}

/// How far the knob travels across its track.
fn distance(theme: &Theme) -> gpui::Pixels {
    let s = &theme.size.switch;
    s.width - s.knob - s.inset * 2.0
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let on = self.press.toggled().is_on();
        let disabled = self.press.is_disabled();
        let status = self.press.status(window, cx);
        let (knob_at, tint) = match self.held {
            Some(_) => (f32::from(u8::from(on)), f32::from(u8::from(on))),
            None => travel(&self.id, on, window, cx),
        };
        let mut looks = style::track(on, &theme).resolve(status, &theme);
        if !disabled && tint > 0.0 && tint < 1.0 {
            let from = style::track(!on, &theme).resolve(status, &theme).rest;
            let (off, on_look) = if on {
                (from, looks.rest)
            } else {
                (looks.rest, from)
            };
            looks.rest = style::mix(&off, &on_look, tint);
        }
        let s = &theme.size.switch;
        let edge = theme.line.control;
        let knob_id = SharedString::from(format!("{}-knob", self.id));
        let track_id = SharedString::from(format!("{}-track", self.id));
        let (knob_selector, track_selector) = (knob_id.clone(), track_id.clone());
        let knob = div()
            .id(knob_id)
            .debug_selector(move || knob_selector.to_string())
            .flex_none()
            .size(s.knob)
            .rounded_full()
            .ml(distance(&theme) * knob_at)
            .bg(style::knob(tint, disabled, &theme));
        let track = div()
            .id(track_id)
            .debug_selector(move || track_selector.to_string())
            .flex()
            .flex_none()
            .items_center()
            .w(s.width)
            .h(s.height)
            .px(s.inset - edge)
            .rounded_full()
            .border(edge)
            .child(knob);
        let row = label_row(&self.id, &theme);
        let label = self.label_shown.then(|| self.label.clone());
        let row_layers = style::row(&theme);
        if let Some(held) = self.held {
            let still = if disabled {
                Status::Disabled
            } else {
                Status::Ready
            };
            let look = held.of(&style::track(on, &theme).resolve(still, &theme));
            let content = row_layers.resolve(still, &theme).rest.content;
            return row
                .role(Role::Image)
                .aria_label(held.label(&self.label))
                .when_some(content, |row, color| row.text_color(color))
                .child(press::still(track, &look, &theme))
                .children(label)
                .into_any_element();
        }
        let ring = press::ring_shown(self.focus.as_ref(), window, cx);
        let row = row
            .role(Role::Switch)
            .aria_label(self.label.clone())
            .child(press::part(track, &looks, ring, &theme))
            .children(label);
        let on_toggle = self.on_toggle;
        let value = self.press.toggled();
        let press = self.press.ring_on_part().on_click(move |_, window, cx| {
            if let Some(toggle) = &on_toggle {
                toggle(value.next(), window, cx);
            }
        });
        press.wire(row, &row_layers, window, cx).into_any_element()
    }
}
