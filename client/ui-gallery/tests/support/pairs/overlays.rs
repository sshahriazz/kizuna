//! The colour pairs of the overlay components (K16, docs/04 §9.9; the shortcut sheet K23) and
//! the key cap (§9.7), kept apart so `pairs.rs` stays short. Read with the rest through
//! [`super::declared`].
//!
//! The live overlays are closed while the contrast test draws a preview, so what it measures
//! is their triggers and the panels held still; the open panels' pairs are declared too (an
//! overlay sits on `bg-overlay`, its edge against what is under it). Edges are seen from
//! inside too, on their own fill, where GPUI paints them: the secondary triggers' on
//! `bg-raised`, a panel's on `bg-overlay`, a key cap's on its `bg-control`.

use super::{PAGE, Pair, decor, text, ui};

/// The overlay components' pairs, by registry name.
pub const PAIRS: &[(&str, &[Pair])] = &[
    (
        "Key cap",
        &[
            // The caption, on the page.
            text("text-muted", PAGE),
            // A cap on the page: its keys on bg-control, and its subtle edge.
            text("text-secondary", "bg-control@bg-app"),
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-control@bg-app"),
        ],
    ),
    (
        "Popover",
        &[
            // The caption, on the page.
            text("text-muted", PAGE),
            // The secondary trigger at rest, hovered and pressed; its edge and focus ring.
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
            ui("focus-ring", PAGE),
            // The open panel: the address on it, its edge (border-strong in high contrast).
            text("text-secondary", "bg-overlay"),
            decor("border-edge", PAGE),
            // Its buttons on the panel: secondary and primary, and their edges.
            text("text-on-accent", "accent-solid"),
            decor("border-strong", "bg-overlay"),
            decor("accent-solid", "bg-overlay"),
            ui("focus-ring", "bg-overlay"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Tooltip",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // The live controls at rest (icon buttons, a ghost button, the cut label), under
            // the pointer and pressed; the disabled one; the focus ring.
            text("text-secondary", PAGE),
            text("text-primary", "bg-hover@bg-app"),
            text("text-primary", "bg-pressed@bg-app"),
            text("text-disabled", PAGE),
            ui("focus-ring", PAGE),
            // The panel: its text and a disabled control's reason, and its edge against the
            // page (border-strong in high contrast).
            text("text-primary", "bg-overlay"),
            text("text-secondary", "bg-overlay"),
            decor("border-edge", PAGE),
            decor("border-strong", PAGE),
            // ... seen from inside, on the panel.
            decor("border-edge", "bg-overlay"),
            decor("border-strong", "bg-overlay"),
            // Its key caps: keys on bg-control over the panel, their subtle edge.
            text("text-secondary", "bg-control@bg-overlay"),
            decor("border-subtle", "bg-overlay"),
            decor("border-subtle", "bg-control@bg-overlay"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Dialog",
        &[
            // The captions and the last answer, on the page.
            text("text-muted", PAGE),
            // The secondary triggers at rest, hovered and pressed; their edge and focus ring.
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
            ui("focus-ring", PAGE),
            // The panel: its title, its body, the × at rest, and its edge against the page
            // (border-strong in high contrast).
            text("text-primary", "bg-overlay"),
            text("text-secondary", "bg-overlay"),
            text("text-primary", "bg-hover@bg-overlay"),
            decor("border-edge", PAGE),
            // Its notice: why its Save didn't go.
            text("danger-text", "bg-overlay"),
            // Its buttons on the panel: secondary, danger and primary, their edges, the ring.
            text("text-on-danger", "danger-solid"),
            text("text-on-accent", "accent-solid"),
            decor("border-strong", "bg-overlay"),
            decor("danger-solid", "bg-overlay"),
            decor("danger-solid", "danger-solid"),
            decor("accent-solid", "bg-overlay"),
            decor("accent-solid", "accent-solid"),
            ui("focus-ring", "bg-overlay"),
            // The rules round a body that scrolls.
            decor("border-subtle", "bg-overlay"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Quick switcher",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // The secondary trigger at rest, hovered and pressed; its edge and focus ring.
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
            ui("focus-ring", PAGE),
            // The panel and its edge against the page (border-strong in high contrast), and
            // seen from inside, on the panel.
            decor("border-edge", PAGE),
            decor("border-strong", PAGE),
            decor("border-edge", "bg-overlay"),
            decor("border-strong", "bg-overlay"),
            // The field: its icon and placeholder, the words typed.
            text("text-muted", "bg-overlay"),
            text("text-primary", "bg-overlay"),
            // The group labels and the rows: a row's name and where it is, at rest and
            // current, its glyph; the unread dot and the mention badge.
            text("text-secondary", "bg-overlay"),
            text("text-primary", "bg-hover@bg-overlay"),
            text("text-muted", "bg-hover@bg-overlay"),
            text("text-secondary", "bg-hover@bg-overlay"),
            text("text-primary", "bg-pressed@bg-overlay"),
            ui("unread-dot", "bg-overlay"),
            ui("unread-dot", "bg-hover@bg-overlay"),
            text("badge-text", "badge-bg"),
            ui("badge-bg", "bg-overlay"),
            ui("badge-bg", "bg-hover@bg-overlay"),
            ui("focus-ring", "bg-overlay"),
            // The rules under the field and over the footer, and the list box's edge.
            decor("border-subtle", "bg-overlay"),
            // The footer's key caps: keys on bg-control over the panel, their edge.
            text("text-secondary", "bg-control@bg-overlay"),
            decor("border-subtle", "bg-control@bg-overlay"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Sheet",
        &[
            // The caption, on the page.
            text("text-muted", PAGE),
            // The secondary trigger at rest, hovered and pressed; its edge and focus ring.
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
            ui("focus-ring", PAGE),
            // The panel: the title and the settings' names, their lines and the ×, and the
            // panel's edge against the page (border-strong in high contrast).
            text("text-primary", "bg-overlay"),
            text("text-secondary", "bg-overlay"),
            text("text-primary", "bg-hover@bg-overlay"),
            decor("border-edge", PAGE),
            // The action bar's buttons on the panel, their edges, and the ring.
            text("text-on-accent", "accent-solid"),
            decor("border-strong", "bg-overlay"),
            decor("accent-solid", "bg-overlay"),
            ui("focus-ring", "bg-overlay"),
            // The rules under the header and above the action bar.
            decor("border-subtle", "bg-overlay"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Shortcut sheet",
        &[
            // The captions and what its foot did last, on the page.
            text("text-muted", PAGE),
            // The secondary trigger at rest, hovered and pressed; its edge and focus ring.
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
            ui("focus-ring", PAGE),
            // The panel: its title and rows; the group labels, "then" between a sequence's
            // caps and the line that says nothing matched; its edge against the page
            // (border-strong in high contrast) and the rule under the title.
            text("text-primary", "bg-overlay"),
            text("text-muted", "bg-overlay"),
            decor("border-edge", PAGE),
            // The filter: its text, placeholder and icons on the sunken fill, and its edge.
            text("text-primary", "bg-sunken"),
            text("text-muted", "bg-sunken"),
            ui("text-secondary", "bg-sunken"),
            ui("border-control", "bg-overlay"),
            ui("border-control", "bg-sunken"),
            // A row hovered or pressed, and the ring of keyboard focus.
            text("text-primary", "bg-hover@bg-overlay"),
            text("text-primary", "bg-pressed@bg-overlay"),
            ui("focus-ring", "bg-overlay"),
            // Key caps: the keys on bg-control over the panel, and their subtle edge (the same
            // as the rules under the title and over the foot), seen from inside too.
            text("text-secondary", "bg-control@bg-overlay"),
            decor("border-subtle", "bg-overlay"),
            decor("border-subtle", "bg-control@bg-overlay"),
            // The list's scrollbar thumb, at rest and hovered.
            decor("border-strong", "bg-overlay"),
            ui("text-muted", "bg-overlay"),
            // The foot's ghost button at rest.
            text("text-secondary", "bg-overlay"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Toast",
        &[
            // The caption, on the page.
            text("text-muted", PAGE),
            // The secondary buttons that push toasts; their edge and focus ring.
            text("text-primary", "bg-raised"),
            text("text-primary", "bg-hover@bg-raised"),
            text("text-primary", "bg-pressed@bg-raised"),
            decor("border-strong", PAGE),
            decor("border-strong", "bg-raised"),
            ui("focus-ring", PAGE),
            // A neutral toast: the message on the overlay, its soft action at rest, hovered
            // and pressed, its × at rest and hovered, its edge (border-strong in high contrast).
            text("text-primary", "bg-overlay"),
            text("text-primary", "bg-control@bg-overlay"),
            text("text-primary", "bg-pressed@bg-overlay"),
            text("text-primary", "bg-hover@bg-pressed@bg-overlay"),
            text("text-secondary", "bg-overlay"),
            text("text-primary", "bg-hover@bg-overlay"),
            ui("focus-ring", "bg-overlay"),
            decor("border-edge", PAGE),
            decor("border-edge", "bg-overlay"),
            decor("border-strong", "bg-overlay"),
            // A person's toast: Mei Chen's initials on her hue, and the face's edge over it.
            text("text-on-avatar", "avatar-11"),
            decor("border-edge", "avatar-11"),
            // A toast in each status: the message, the icon and the × on its -bg; its soft
            // action at rest and (on_tone) hovered or pressed; the × hovered; the ring; its
            // -border edge against the page, on its fill and over its bar, and the -solid bar
            // on its fill.
            text("text-primary", "success-bg"),
            ui("success-text", "success-bg"),
            text("text-secondary", "success-bg"),
            text("text-primary", "bg-control@success-bg"),
            text("text-primary", "bg-pressed@success-bg"),
            text("text-primary", "bg-hover@success-bg"),
            ui("focus-ring", "success-bg"),
            decor("success-border", PAGE),
            decor("success-border", "success-bg"),
            decor("success-border", "success-solid"),
            decor("success-solid", "success-bg"),
            text("text-primary", "warning-bg"),
            ui("warning-text", "warning-bg"),
            text("text-secondary", "warning-bg"),
            text("text-primary", "bg-control@warning-bg"),
            text("text-primary", "bg-pressed@warning-bg"),
            text("text-primary", "bg-hover@warning-bg"),
            ui("focus-ring", "warning-bg"),
            decor("warning-border", PAGE),
            decor("warning-border", "warning-bg"),
            decor("warning-border", "warning-solid"),
            decor("warning-solid", "warning-bg"),
            text("text-primary", "danger-bg"),
            ui("danger-text", "danger-bg"),
            text("text-secondary", "danger-bg"),
            text("text-primary", "bg-control@danger-bg"),
            text("text-primary", "bg-pressed@danger-bg"),
            text("text-primary", "bg-hover@danger-bg"),
            ui("focus-ring", "danger-bg"),
            decor("danger-border", PAGE),
            decor("danger-border", "danger-bg"),
            decor("danger-border", "danger-solid"),
            decor("danger-solid", "danger-bg"),
            text("text-primary", "info-bg"),
            ui("info-text", "info-bg"),
            text("text-secondary", "info-bg"),
            text("text-primary", "bg-control@info-bg"),
            text("text-primary", "bg-pressed@info-bg"),
            text("text-primary", "bg-hover@info-bg"),
            ui("focus-ring", "info-bg"),
            decor("info-border", PAGE),
            decor("info-border", "info-bg"),
            decor("info-border", "info-solid"),
            decor("info-solid", "info-bg"),
            // The preview's frame.
            decor("border-subtle", PAGE),
        ],
    ),
];
