//! The pairs the choices draw (docs/04 §9.2): checkboxes, radio groups and their dot, switches,
//! segmented controls and tabs. Kept apart from the other components' to keep each file short.

use super::join::concat;
use super::{PAGE, Pair, decor, ring_edge, text, ui, ui_over};

/// The box of a checkbox or the circle of a radio, in every state: its edge on the page and on
/// its `bg-sunken`, and on the `bg-hover` laid on the page in its place under the pointer and
/// pressed (K25: over `bg-sunken` the layers dropped `border-control` under 3:1); the mark on
/// `accent-solid` (and its `-hover`), whose edge is its own fill; the ring, and the focused
/// edge on each fill; and disabled, its edge on the page and on its `bg-control`.
const MARK: [Pair; 15] = [
    ui("border-control", PAGE),
    ui("border-control", "bg-sunken"),
    ui("border-control", "bg-hover@bg-app"),
    ui("text-on-accent", "accent-solid"),
    ui("text-on-accent", "accent-solid-hover"),
    ui("accent-solid", PAGE),
    decor("accent-solid-hover", PAGE),
    decor("accent-solid", "accent-solid"),
    decor("accent-solid-hover", "accent-solid-hover"),
    ui("focus-ring", PAGE),
    ring_edge("bg-sunken"),
    ring_edge("accent-solid"),
    ui("text-disabled", "bg-control@bg-app"),
    decor("border-subtle", PAGE),
    decor("border-subtle", "bg-control@bg-app"),
];

/// The labels beside a box, circle or track, and the captions: on the page, and disabled.
const LABELS: [Pair; 3] = [
    text("text-primary", PAGE),
    text("text-muted", PAGE),
    text("text-disabled", PAGE),
];

/// A checkbox: its box and its label.
const CHECKBOX: [Pair; 18] = concat(&MARK, &LABELS);

/// A radio group: its circles, their labels, and the group's label.
const RADIO: [Pair; 19] = concat(&CHECKBOX, &[text("text-secondary", PAGE)]);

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
            // The track's edge seen from inside: its own fill when on. At the knob's end the
            // frame shows the edge over the knob (painted after it); there it is seen against
            // the page, the off edge (and the knob) in border-control, the on edge in the
            // track's fill.
            decor("accent-solid", "accent-solid"),
            decor("accent-solid-hover", "accent-solid-hover"),
            ui_over("border-control", PAGE, "border-control"),
            ui_over("accent-solid", PAGE, "text-on-accent"),
            decor("accent-solid-hover", "text-on-accent"),
            // The ring, the focused edge (on each fill, and over each knob), and disabled
            // (its edge on its bg-control, and over its knob).
            ui("focus-ring", PAGE),
            ring_edge("bg-sunken"),
            ring_edge("accent-solid"),
            ring_edge("border-control"),
            ring_edge("text-on-accent"),
            ui("text-disabled", "bg-control@bg-app"),
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-control@bg-app"),
            decor("border-subtle", "text-disabled"),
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
            // The selected tab's bar, the ring, and the rule along the bar's bottom. The bar
            // is seen against the tab, at rest and under the pointer (pressed, the selected
            // tab keeps bg-hover, K25: over bg-pressed the bar fell under 3:1); where it lies
            // over the rule (and the layer over it) the frame shows it there.
            ui("accent-solid", PAGE),
            ui("accent-solid", "bg-hover@bg-app"),
            ui_over("accent-solid", PAGE, "border-subtle"),
            ui_over("accent-solid", "bg-hover@bg-app", "bg-hover@border-subtle"),
            ui("focus-ring", PAGE),
            decor("border-subtle", PAGE),
            // A hovered or pressed tab's layer reaches over the rule at its foot.
            decor("bg-hover", "border-subtle@bg-app"),
            decor("bg-pressed", "border-subtle@bg-app"),
        ],
    ),
];
