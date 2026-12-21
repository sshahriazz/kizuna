//! The colour pairs of rows and their marks (K17): list items, nav rows, section headers,
//! expandable rows, the unread dot, count badges, the rail's pills and the jump pill.

use super::{PAGE, Pair, decor, text, ui};

pub const PAIRS: &[(&str, &[Pair])] = &[
    (
        "List item",
        &[
            // The captions; a line row's detail and a time, at rest, hovered and pressed.
            text("text-muted", PAGE),
            text("text-muted", "bg-hover@bg-app"),
            text("text-muted", "bg-pressed@bg-app"),
            // Rows on the page at rest (a nav row's resting text-secondary held in focus),
            // hovered or current, pressed, and disabled.
            text("text-primary", PAGE),
            text("text-secondary", PAGE),
            text("text-primary", "bg-hover@bg-app"),
            text("text-primary", "bg-pressed@bg-app"),
            text("text-disabled", PAGE),
            // Selected, and the layers over it.
            text("text-primary", "bg-selected"),
            text("text-primary", "bg-hover@bg-selected"),
            text("text-primary", "bg-pressed@bg-selected"),
            // Menu rows in a list box: at rest, current or hovered, pressed, disabled.
            text("text-primary", "bg-overlay"),
            text("text-primary", "bg-hover@bg-overlay"),
            text("text-primary", "bg-pressed@bg-overlay"),
            text("text-disabled", "bg-overlay"),
            // A tall row's action, shown on the hovered row, and itself hovered and pressed.
            text("text-secondary", "bg-hover@bg-app"),
            text("text-primary", "bg-hover@bg-hover@bg-app"),
            text("text-primary", "bg-pressed@bg-hover@bg-app"),
            // The unread dot at an unread row's end.
            ui("unread-dot", PAGE),
            // The ring of keyboard focus, inside the row.
            ui("focus-ring", PAGE),
            ui("focus-ring", "bg-overlay"),
            ui("focus-ring", "bg-selected"),
            // A selected nav row's ring (where the identity has one), and the layers under
            // it: the fill marks it.
            decor("accent-border", "bg-selected"),
            decor("accent-border", "bg-hover@bg-selected"),
            decor("accent-border", "bg-pressed@bg-selected"),
            // The list box's edge.
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-overlay"),
            // A tall row's excerpt: its matched words marked on bg-highlight (the search
            // overlay's results).
            decor("bg-highlight", PAGE),
            text("text-primary", "bg-highlight"),
        ],
    ),
    (
        "Nav item",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // Rows at rest, unread, muted or dimmed (and the Inbox count, the lock, bell-off);
            // the section header at rest and under the pointer (no fill), its add button at
            // rest. The add button's layers are the hovered and pressed pairs below.
            text("text-secondary", "bg-sidebar"),
            text("text-primary", "bg-sidebar"),
            text("text-muted", "bg-sidebar"),
            // Hovered, pressed, selected and the layers over it, disabled.
            text("text-primary", "bg-hover@bg-sidebar"),
            text("text-primary", "bg-pressed@bg-sidebar"),
            text("text-primary", "bg-selected"),
            text("text-primary", "bg-hover@bg-selected"),
            text("text-primary", "bg-pressed@bg-selected"),
            text("text-disabled", "bg-sidebar"),
            // Mention badges, on a row and on the selected row.
            text("badge-text", "badge-bg"),
            ui("badge-bg", "bg-sidebar"),
            ui("badge-bg", "bg-selected"),
            // The ring of keyboard focus, inside the row.
            ui("focus-ring", "bg-sidebar"),
            ui("focus-ring", "bg-selected"),
            // A selected row's ring (where the identity has one), and the layers under it: the
            // fill marks it.
            decor("accent-border", "bg-selected"),
            decor("accent-border", "bg-hover@bg-selected"),
            decor("accent-border", "bg-pressed@bg-selected"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Section header",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // The label and chevron at rest, under the pointer, and disabled.
            text("text-muted", "bg-sidebar"),
            text("text-secondary", "bg-sidebar"),
            text("text-disabled", "bg-sidebar"),
            // Its add button, hovered and pressed.
            text("text-primary", "bg-hover@bg-sidebar"),
            text("text-primary", "bg-pressed@bg-sidebar"),
            // The ring of keyboard focus.
            ui("focus-ring", "bg-sidebar"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Expandable row",
        &[
            // The label at rest, hovered and pressed; disabled.
            text("text-primary", PAGE),
            text("text-primary", "bg-hover@bg-app"),
            text("text-primary", "bg-pressed@bg-app"),
            text("text-disabled", PAGE),
            // The detail line and the chevron, at rest, hovered and pressed.
            text("text-muted", PAGE),
            text("text-muted", "bg-hover@bg-app"),
            text("text-muted", "bg-pressed@bg-app"),
            // The ring of keyboard focus, inside the row.
            ui("focus-ring", PAGE),
            // The details' well: its lines, and its edge (border-strong in high contrast), on
            // the page and seen from inside.
            text("text-primary", "bg-sunken"),
            text("text-secondary", "bg-sunken"),
            decor("border-subtle", PAGE),
            decor("border-strong", PAGE),
            decor("border-subtle", "bg-sunken"),
            decor("border-strong", "bg-sunken"),
        ],
    ),
    (
        "Jump pill",
        &[
            // The captions, and the live list's messages.
            text("text-muted", PAGE),
            text("text-primary", PAGE),
            // "N new messages" and "Jump to first unread": primary, at rest and hovered.
            text("text-on-accent", "accent-solid"),
            text("text-on-accent", "accent-solid-hover"),
            ui("accent-solid", PAGE),
            decor("accent-solid-hover", PAGE),
            // ... their edge, their own fill.
            decor("accent-solid", "accent-solid"),
            decor("accent-solid-hover", "accent-solid-hover"),
            // "Jump to present", and the add button: secondary at rest, hovered, pressed, and
            // its edge (seen from inside too).
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
            // The ring of keyboard focus (and the bordered pill's edge in it).
            ui("focus-ring", PAGE),
            // The live list's scrollbar thumb, at rest and hovered, and its frame.
            ui("text-muted", PAGE),
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Unread dot",
        &[
            text("text-muted", PAGE),
            ui("unread-dot", "bg-sidebar"),
            ui("unread-dot", "bg-rail"),
            ui("unread-dot", "bg-selected"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Count badge",
        &[
            text("text-muted", PAGE),
            text("badge-text", "badge-bg"),
            ui("badge-bg", "bg-sidebar"),
            ui("badge-bg", "bg-rail"),
            ui("badge-bg", "bg-selected"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Reorder",
        &[
            // The rows at rest, and one that can't move.
            text("text-primary", PAGE),
            text("text-disabled", PAGE),
            // The lifted row's place, kept open in `bg-control`.
            decor("bg-control", PAGE),
            // The dragged name under the pointer: an overlay with its edge (seen from inside).
            text("text-primary", "bg-overlay"),
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-overlay"),
        ],
    ),
    (
        "Rail pill",
        &[
            text("text-muted", PAGE),
            ui("accent-solid", "bg-rail"),
            ui("unread-dot", "bg-rail"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
];
