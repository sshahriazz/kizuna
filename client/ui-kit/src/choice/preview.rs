//! The Gallery pages of checkboxes, radio groups and switches: live ones the page keeps the
//! value of, every state held still beside them (hover, pressed, focus), and disabled.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, FocusHandle, IntoElement, ParentElement as _, Styled as _, Window, div,
};

use super::{Checkbox, RadioGroup, Switch, checkbox, radio, radio_group, switch};
use crate::ActiveTheme as _;
use crate::button::preview::{row, stops};
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::traits::{Disableable as _, ToggleState, Toggleable as _};

/// The next Tab stop (the preview counts them, so there is always one).
fn next(stops: &mut impl Iterator<Item = FocusHandle>, cx: &mut App) -> FocusHandle {
    stops.next().unwrap_or_else(|| cx.focus_handle())
}

/// A column of captioned rows, `space-6` apart.
fn page(rows: impl IntoIterator<Item = Div>, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(cx.theme().space.s6)
        .children(rows)
        .into_any_element()
}

/// The values the checkbox page keeps.
struct Checks {
    values: [ToggleState; 3],
}

/// Live Tab stops in the checkbox preview.
const CHECK_STOPS: usize = 3;

impl Component for Checkbox {
    const NAME: &'static str = "Checkbox";
    const SCOPE: Scope = Scope::Choices;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "An on-or-off choice, or a parent of several that is \
        mixed when some are on (docs/04 §9.2). The whole row toggles; the check mark grows in. \
        Off, on and mixed, every state, and disabled.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut stops = stops("checkbox-preview-focus", CHECK_STOPS, window, cx);
        let checks = window.use_keyed_state("checkbox-preview", cx, |_, _| Checks {
            values: [
                ToggleState::Off,
                ToggleState::On,
                ToggleState::Indeterminate,
            ],
        });
        let values = checks.read(cx).values;
        let labels = ["Notify me", "Show link previews", "Select all"];
        let live: Vec<Checkbox> = (0..3)
            .map(|i| {
                let checks = checks.clone();
                checkbox(format!("checkbox-live-{i}"), labels[i])
                    .toggle_state(values[i])
                    .focusable(&next(&mut stops, cx))
                    .on_toggle(move |value, window, cx| {
                        checks.update(cx, |c, _| c.values[i] = value);
                        window.refresh();
                    })
            })
            .collect();
        // Off and on pictures carry different labels, so each is told apart by name.
        let held = |value: ToggleState, name: &str, label: &'static str| {
            Held::ALL.map(|held| {
                checkbox(format!("checkbox-{name}-{}", held.name()), label)
                    .toggle_state(value)
                    .held(held)
            })
        };
        let disabled = [
            ToggleState::Off,
            ToggleState::On,
            ToggleState::Indeterminate,
        ]
        .map(|value| {
            checkbox(format!("checkbox-disabled-{value:?}"), "Notify me")
                .toggle_state(value)
                .disabled(true)
        });
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        page(
            [
                row("Off, on and mixed", live, t),
                row(
                    "Off: hover, pressed, focus",
                    held(ToggleState::Off, "off", labels[0]),
                    t,
                ),
                row(
                    "On: hover, pressed, focus",
                    held(ToggleState::On, "on", labels[1]),
                    t,
                ),
                row("Disabled: off, on, mixed", disabled, t),
            ],
            cx,
        )
    }
}

/// The values the radio page keeps.
struct Radios {
    tone: Option<usize>,
    layout: Option<usize>,
}

/// A radio group of the notification choices, with element `id`.
fn notify(id: &str) -> RadioGroup {
    radio_group(id.to_owned(), "Notify me about")
        .child(radio("All messages"))
        .child(radio("Mentions only"))
        .child(radio("Nothing"))
}

impl Component for RadioGroup {
    const NAME: &'static str = "Radio group";
    const SCOPE: Scope = Scope::Choices;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "One choice of a few, all shown (docs/04 §9.2): one Tab \
        stop, the arrow keys move and choose. In a column and in a row, every state, with an \
        unavailable option, and disabled.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let radios = window.use_keyed_state("radio-preview", cx, |_, _| Radios {
            tone: Some(1),
            layout: Some(0),
        });
        let (tone, layout) = {
            let r = radios.read(cx);
            (r.tone, r.layout)
        };
        let (a, b) = (radios.clone(), radios);
        let column = notify("radio-live")
            .chosen(tone)
            .on_change(move |i, window, cx| {
                a.update(cx, |r, _| r.tone = Some(i));
                window.refresh();
            });
        let across = radio_group("radio-row", "Message layout")
            .horizontal(true)
            .child(radio("Cozy"))
            .child(radio("Compact"))
            .child(radio("Bubbles").disabled(true))
            .chosen(layout)
            .on_change(move |i, window, cx| {
                b.update(cx, |r, _| r.layout = Some(i));
                window.refresh();
            });
        let held = Held::ALL.map(|held| {
            notify(&format!("radio-{}", held.name()))
                .chosen(Some(0))
                .held(held)
        });
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        page(
            [
                row("In a column", [column], t),
                row("In a row, one option unavailable", [across], t),
                row("Hover, pressed, focus", held, t),
                row(
                    "Disabled",
                    [notify("radio-disabled").chosen(Some(0)).disabled(true)],
                    t,
                ),
            ],
            cx,
        )
    }
}

/// The values the switch page keeps.
struct Switches {
    values: [bool; 2],
}

/// Live Tab stops in the switch preview.
const SWITCH_STOPS: usize = 2;

impl Component for Switch {
    const NAME: &'static str = "Switch";
    const SCOPE: Scope = Scope::Choices;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A setting that applies at once, on or off (docs/04 \
        §9.2): the knob slides on a spring and the track's colour follows it. With and without \
        its label shown, every state, and disabled.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut stops = stops("switch-preview-focus", SWITCH_STOPS, window, cx);
        let switches = window.use_keyed_state("switch-preview", cx, |_, _| Switches {
            values: [false, true],
        });
        let values = switches.read(cx).values;
        let live: Vec<Switch> = (0..2)
            .map(|i| {
                let switches = switches.clone();
                switch(format!("switch-live-{i}"), "Show who is online")
                    .label_shown(i == 0)
                    .toggle_state(values[i])
                    .focusable(&next(&mut stops, cx))
                    .on_toggle(move |on, window, cx| {
                        switches.update(cx, |s, _| s.values[i] = on);
                        window.refresh();
                    })
            })
            .collect();
        // Off and on pictures carry different labels, so each is told apart by name.
        let held = |on: bool| {
            let label = if on { "Show who is online" } else { "Sounds" };
            Held::ALL.map(|held| {
                switch(format!("switch-{on}-{}", held.name()), label)
                    .toggle_state(on)
                    .held(held)
            })
        };
        let disabled = [false, true].map(|on| {
            switch(format!("switch-disabled-{on}"), "Sounds")
                .toggle_state(on)
                .disabled(true)
        });
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        page(
            [
                row("Labelled, and heard only (its label elsewhere)", live, t),
                row("Off: hover, pressed, focus", held(false), t),
                row("On: hover, pressed, focus", held(true), t),
                row("Disabled: off, on", disabled, t),
            ],
            cx,
        )
    }
}
