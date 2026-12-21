//! The colour pairs of the form components (K14, docs/04 §9.3 and §9.4's setting row), kept
//! apart so `pairs.rs` stays short. Read with the rest through [`super::declared`].

use super::{PAGE, Pair, decor, ring_edge, text, ui};

/// The form components' pairs, by registry name.
pub const PAIRS: &[(&str, &[Pair])] = &[
    (
        "Text field",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // The text, the placeholder and the unit on the field's sunken fill; disabled text.
            text("text-primary", "bg-sunken"),
            text("text-muted", "bg-sunken"),
            text("text-disabled", "bg-sunken"),
            // The leading icon, and the clear and show buttons' icons at rest.
            ui("text-muted", "bg-sunken"),
            ui("text-secondary", "bg-sunken"),
            // A secret shown: its show toggle on.
            text("accent-text", "bg-selected"),
            // The field's edge, against the page and its own fill.
            ui("border-control", PAGE),
            ui("border-control", "bg-sunken"),
            // Read-only and disabled fields' edge, on the page and seen from inside.
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-sunken"),
        ],
    ),
    (
        "Copy field",
        &[
            text("text-muted", PAGE),
            // The value in its read-only field, and its subtle edge (seen from inside too).
            text("text-primary", "bg-sunken"),
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-sunken"),
            // The Small secondary Copy button and its icon, and its edge (seen from inside too).
            text("text-primary", "bg-raised"),
            ui("text-primary", "bg-raised"),
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
        ],
    ),
    (
        "Form field",
        &[
            // The captions and the labels, the hints.
            text("text-muted", PAGE),
            text("text-primary", PAGE),
            // The error line: its words and its icon.
            text("danger-text", PAGE),
            ui("danger-text", PAGE),
            // The fields: text, a unit, disabled text, on the sunken fill.
            text("text-primary", "bg-sunken"),
            text("text-muted", "bg-sunken"),
            text("text-disabled", "bg-sunken"),
            // The fields' edges: editable, in error, read-only and disabled.
            ui("border-control", PAGE),
            ui("border-control", "bg-sunken"),
            ui("danger-solid", PAGE),
            ui("danger-solid", "bg-sunken"),
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-sunken"),
            // The Small secondary button standing for another control, and its edge (seen from
            // inside too).
            text("text-primary", "bg-raised"),
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
        ],
    ),
    (
        "Rules checklist",
        &[
            text("text-muted", PAGE),
            decor("border-subtle", PAGE),
            // Each rule's words, its check when met and its minus until then.
            text("text-secondary", PAGE),
            ui("success-text", PAGE),
            ui("text-muted", PAGE),
        ],
    ),
    (
        "Field trigger",
        &[
            // The captions.
            text("text-muted", PAGE),
            // The placeholder and its icon on the sunken fill; disabled.
            text("text-muted", "bg-sunken"),
            ui("text-muted", "bg-sunken"),
            text("text-disabled", "bg-sunken"),
            // The edge at rest and disabled, hovered, and with keyboard focus, on the page and
            // seen from inside.
            decor("border-subtle", PAGE),
            decor("border-strong", PAGE),
            ui("focus-ring", PAGE),
            decor("border-subtle", "bg-sunken"),
            decor("border-strong", "bg-sunken"),
            ring_edge("bg-sunken"),
        ],
    ),
    (
        "Setting row",
        &[
            // The captions, and the preview's frame.
            text("text-muted", PAGE),
            decor("border-subtle", PAGE),
            // On the panel: each setting's name, the line about it and the lock's words and icon.
            text("text-primary", "bg-raised"),
            text("text-muted", "bg-raised"),
            ui("text-muted", "bg-raised"),
            // The panel's edge (border-strong in high contrast) and the rules between its rows.
            decor("border-edge", PAGE),
            decor("border-strong", PAGE),
            decor("border-subtle", "bg-raised"),
            // The rows' Small secondary buttons on the panel, one disabled, and their edges
            // (the disabled one's is the rules' border-subtle).
            text("text-disabled", "bg-raised"),
            decor("border-strong", "bg-raised"),
            // A text field in the label column: its text and edge on the panel.
            text("text-primary", "bg-sunken"),
            ui("border-control", "bg-raised"),
            ui("border-control", "bg-sunken"),
            // One in error: its edge (seen from inside too), and the error line's words and
            // icon under it on the panel.
            ui("danger-solid", "bg-raised"),
            ui("danger-solid", "bg-sunken"),
            text("danger-text", "bg-raised"),
            ui("danger-text", "bg-raised"),
            // A group: the icon's monogram, its initials on its hue.
            text("text-on-avatar", "avatar-3"),
        ],
    ),
];
