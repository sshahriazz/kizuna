//! The pairs the press core and the first controls draw: the press specimen, icons and icon
//! moments, buttons, icon buttons, links, the toolbar and the action bar. Moved out of
//! `pairs.rs` to keep it short (lead, 2026-12-10).
//!
//! An edge is seen from both sides: on the surface outside it and on the control's own fill
//! inside it, where GPUI paints it (over the fill). Each edge is declared on both; inside, an
//! edge at rest is decorative where the fill marks the control (docs/04 §2.3), and a filled
//! button's edge is its own fill. A focused control's edge is [`ring_edge`].

use super::{PAGE, Pair, decor, ring_edge, text, ui};

pub const PAIRS: &[(&str, &[Pair])] = &[
    (
        "Press specimen",
        &[
            // The size captions, on the page.
            text("text-muted", PAGE),
            // The plate at rest and busy; disabled keeps the fill.
            text("text-secondary", "bg-raised"),
            text("text-disabled", "bg-raised"),
            // Hover and pressed lay their state layer over the plate.
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            // Selected, on and mixed.
            text("text-primary", "bg-selected"),
            // The ring of keyboard focus.
            ui("focus-ring", PAGE),
            // The plate's edge at rest, and disabled.
            decor("border-edge", PAGE),
            decor("border-subtle", PAGE),
            // ... seen from inside: on the plate, its state layers and selected; disabled; and
            // focused.
            decor("border-edge", "bg-raised"),
            decor("border-edge", "bg-hover@bg-raised"),
            decor("border-edge", "bg-pressed@bg-raised"),
            decor("border-edge", "bg-selected"),
            decor("border-subtle", "bg-raised"),
            ring_edge("bg-raised"),
        ],
    ),
    (
        "Icon",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // Icons are UI graphics (docs/04 §8.3): every colour drawn on the page, and the
            // two on solid fills (disabled is exempt).
            ui("text-primary", PAGE),
            ui("text-secondary", PAGE),
            ui("text-muted", PAGE),
            ui("accent-text", PAGE),
            ui("success-text", PAGE),
            ui("warning-text", PAGE),
            ui("danger-text", PAGE),
            ui("info-text", PAGE),
            ui("text-disabled", PAGE),
            ui("text-on-accent", "accent-solid"),
            ui("text-on-danger", "danger-solid"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Icon moment",
        &[
            // The icons at rest, the copied check, and the reduced tint toward accent-text.
            ui("text-secondary", PAGE),
            ui("success-text", PAGE),
            ui("accent-text", PAGE),
            // The plates that play them: press specimens at rest on the page.
            text("text-secondary", "bg-raised"),
            decor("border-edge", PAGE),
            decor("border-edge", "bg-raised"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Button",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // Primary and danger at rest, and under the pointer or pressed (their -hover fill).
            text("text-on-accent", "accent-solid"),
            text("text-on-accent", "accent-solid-hover"),
            text("text-on-danger", "danger-solid"),
            text("text-on-danger", "danger-solid-hover"),
            // Secondary at rest, hovered and pressed (joined buttons are secondary).
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            // Soft at rest, hovered (bg-pressed where its bg-control was) and pressed.
            text("text-primary", "bg-control@bg-app"),
            text("text-primary", "bg-pressed@bg-app"),
            text("text-primary", "bg-hover@bg-pressed@bg-app"),
            // Ghost at rest and hovered (pressed is soft's hover stack).
            text("text-secondary", PAGE),
            text("text-primary", "bg-hover@bg-app"),
            // A destructive ghost at rest, and hovered or pressed (it keeps bg-hover).
            text("danger-text", PAGE),
            text("danger-text", "bg-hover@bg-app"),
            // A toggle that is on.
            text("accent-text", "bg-selected"),
            // Disabled: primary and danger on bg-control, secondary on its own fill, the rest
            // on the page.
            text("text-disabled", "bg-control@bg-app"),
            text("text-disabled", "bg-raised"),
            text("text-disabled", PAGE),
            // The filled buttons' edges, at rest and under the pointer, and the focus ring's
            // edge on a bordered button.
            ui("accent-solid", PAGE),
            ui("danger-solid", PAGE),
            ui("focus-ring", PAGE),
            decor("accent-solid-hover", PAGE),
            decor("danger-solid-hover", PAGE),
            // Secondary's edge, and every disabled edge.
            decor("border-strong", PAGE),
            decor("border-subtle", PAGE),
            // ... seen from inside: the filled buttons' edges are their own fill, at rest and
            // under the pointer; secondary's on its fill, its layers and on (a joined middle
            // button's square edge is painted as fills of the same colour); disabled on
            // bg-control and on secondary's fill; and focused.
            decor("accent-solid", "accent-solid"),
            decor("accent-solid-hover", "accent-solid-hover"),
            decor("danger-solid", "danger-solid"),
            decor("danger-solid-hover", "danger-solid-hover"),
            decor("border-strong", "bg-raised"),
            decor("border-strong", "bg-hover@bg-raised"),
            decor("border-strong", "bg-pressed@bg-raised"),
            decor("border-strong", "bg-selected"),
            decor("border-subtle", "bg-control@bg-app"),
            decor("border-subtle", "bg-raised"),
            ring_edge("accent-solid"),
            ring_edge("danger-solid"),
            ring_edge("bg-raised"),
        ],
    ),
    (
        "Icon button",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // At rest, hovered and pressed (icons are held to the text minimum here).
            text("text-secondary", PAGE),
            text("text-primary", "bg-hover@bg-app"),
            text("text-primary", "bg-pressed@bg-app"),
            // A toggle that is on, and the copied check.
            text("accent-text", "bg-selected"),
            text("success-text", PAGE),
            // The send button, and with nothing to send.
            text("text-on-accent", "accent-solid"),
            ui("accent-solid", PAGE),
            text("text-disabled", "bg-control@bg-app"),
            decor("border-subtle", PAGE),
            // ... their edges seen from inside: its own fill, and disabled on bg-control.
            decor("accent-solid", "accent-solid"),
            decor("border-subtle", "bg-control@bg-app"),
            // Disabled on the page.
            text("text-disabled", PAGE),
        ],
    ),
    (
        "Link",
        &[
            // The captions, and the sentence a link sits in.
            text("text-muted", PAGE),
            text("text-primary", PAGE),
            // Accent links at rest and pressed (bg-pressed behind the text); a plain link in
            // secondary text.
            text("accent-text", PAGE),
            text("accent-text", "bg-pressed@bg-app"),
            text("text-secondary", PAGE),
            text("text-disabled", PAGE),
            // The ring in the focus gutter.
            ui("focus-ring", PAGE),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Toolbar",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // Tools at rest, hovered, pressed and disabled on the toolbar's raised fill.
            text("text-muted", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            text("text-disabled", "bg-raised"),
            // The ring of the tool with keyboard focus.
            ui("focus-ring", "bg-raised"),
            // The toolbar's edge (seen from inside too), and the preview's frame.
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Action bar",
        &[
            // The captions and the note, on the page.
            text("text-muted", PAGE),
            // Its buttons: secondary, primary and danger.
            text("text-primary", "bg-raised"),
            text("text-on-accent", "accent-solid"),
            text("text-on-danger", "danger-solid"),
            ui("accent-solid", PAGE),
            ui("danger-solid", PAGE),
            decor("border-strong", PAGE),
            // ... their edges seen from inside: secondary's on its fill, the filled ones their
            // own fill.
            decor("border-strong", "bg-raised"),
            decor("accent-solid", "accent-solid"),
            decor("danger-solid", "danger-solid"),
            // The rule above it.
            decor("border-subtle", PAGE),
        ],
    ),
];
