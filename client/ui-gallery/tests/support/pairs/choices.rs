//! The pairs the choices draw (docs/04 §9.2): checkboxes, radio groups and their dot, switches,
//! segmented controls and tabs. Kept apart from the other components' to keep each file short.

use super::{PAGE, Pair, decor, text, ui};

/// The box of a checkbox or the circle of a radio, in every state: its edge on the page, its
/// state layers over its `bg-sunken`, the mark on `accent-solid` (and its `-hover`), the ring,
/// and disabled.
const MARK: [Pair; 11] = [
    ui("border-control", PAGE),
    ui("border-control", "bg-sunken"),
    decor("bg-hover", "bg-sunken"),
    decor("bg-pressed", "bg-sunken"),
    ui("text-on-accent", "accent-solid"),
    ui("text-on-accent", "accent-solid-hover"),
    ui("accent-solid", PAGE),
    decor("accent-solid-hover", PAGE),
    ui("focus-ring", PAGE),
    ui("text-disabled", "bg-control@bg-app"),
    decor("border-subtle", PAGE),
];

/// The labels beside a box, circle or track, and the captions: on the page, and disabled.
const LABELS: [Pair; 3] = [
    text("text-primary", PAGE),
    text("text-muted", PAGE),
    text("text-disabled", PAGE),
];

/// A checkbox: its box and its label.
const CHECKBOX: [Pair; 14] = concat(&MARK, &LABELS);

/// A radio group: its circles, their labels, and the group's label.
const RADIO: [Pair; 15] = concat(&CHECKBOX, &[text("text-secondary", PAGE)]);

pub const PAIRS: &[(&str, &[Pair])] = &[
    ("Checkbox", &CHECKBOX),
    ("Radio group", &RADIO),
    (
        "Radio dot",
        &[
            // The dot on its chosen circle, and disabled; the caption.
            ui("text-on-accent", "accent-solid"),
            ui("text-disabled", "bg-control@bg-app"),
            text("text-muted", PAGE),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Switch",
        &[
            // Off: the track's edge on the page, and the knob on its bg-sunken; under the
            // pointer (and pressed) the knob on bg-hover laid on the page.
            ui("border-control", PAGE),
            ui("border-control", "bg-sunken"),
            ui("border-control", "bg-hover@bg-app"),
            // On, and under the pointer: the knob on accent-solid and on its -hover.
            ui("text-on-accent", "accent-solid"),
            ui("text-on-accent", "accent-solid-hover"),
            ui("accent-solid", PAGE),
            decor("accent-solid-hover", PAGE),
            // The ring, and disabled.
            ui("focus-ring", PAGE),
            ui("text-disabled", "bg-control@bg-app"),
            decor("border-subtle", PAGE),
            // The labels and captions.
            text("text-primary", PAGE),
            text("text-muted", PAGE),
            text("text-disabled", PAGE),
        ],
    ),
    (
        "Segmented control",
        &[
            // The captions.
            text("text-muted", PAGE),
            // Options on the track at rest, under the pointer and pressed (the label turns
            // text-primary); the chosen one on its plate, and its states.
            text("text-secondary", "bg-control@bg-app"),
            text("text-primary", "bg-hover@bg-control@bg-app"),
            text("text-primary", "bg-pressed@bg-control@bg-app"),
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            // The ring, on the track or on the plate.
            ui("focus-ring", "bg-control@bg-app"),
            ui("focus-ring", "bg-raised"),
            // Disabled options, on the track and on the plate.
            text("text-disabled", "bg-control@bg-app"),
            text("text-disabled", "bg-raised"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Tabs",
        &[
            // The captions; tabs at rest, selected, under the pointer and pressed; disabled.
            text("text-muted", PAGE),
            text("text-secondary", PAGE),
            text("text-primary", PAGE),
            text("text-primary", "bg-hover@bg-app"),
            text("text-primary", "bg-pressed@bg-app"),
            text("text-disabled", PAGE),
            // The selected tab's bar, the ring, and the rule along the bar's bottom.
            ui("accent-solid", PAGE),
            ui("focus-ring", PAGE),
            decor("border-subtle", PAGE),
            // A hovered or pressed tab's layer reaches over the rule at its foot.
            decor("bg-hover", "border-subtle@bg-app"),
            decor("bg-pressed", "border-subtle@bg-app"),
        ],
    ),
];

/// `a` then `b`, as one array of `N` pairs (`N` is their lengths added).
const fn concat<const N: usize>(a: &[Pair], b: &[Pair]) -> [Pair; N] {
    assert!(a.len() + b.len() == N, "N is the two lengths added");
    let mut out = [text("", ""); N];
    let mut i = 0;
    while i < N {
        out[i] = if i < a.len() { a[i] } else { b[i - a.len()] };
        i += 1;
    }
    out
}
