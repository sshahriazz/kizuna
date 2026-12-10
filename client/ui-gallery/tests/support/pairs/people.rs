//! The colour pairs of people, marks and labels (K18, docs/04 §9.5's rail tiles, §9.6's
//! reaction chip, §9.7): avatars, presence, stacks, avatar buttons, rail tiles, tags, status
//! words, icon tiles, chips and reaction chips. Kept apart so `pairs.rs` stays short. Read with
//! the rest through [`super::declared`].

use super::join::concat;
use super::{PAGE, Pair, decor, text, ui};

/// Initials on every person hue (a preview's people are spread over the hues, and a person's
/// hue comes from a hash of their ID).
pub(super) const HUES: [Pair; 7] = [
    text("text-on-avatar", "avatar-1"),
    text("text-on-avatar", "avatar-2"),
    text("text-on-avatar", "avatar-3"),
    text("text-on-avatar", "avatar-4"),
    text("text-on-avatar", "avatar-5"),
    text("text-on-avatar", "avatar-6"),
    text("text-on-avatar", "avatar-self"),
];

/// Every presence mark on `bg`, a shape with its ring in `bg` (Away is a path, not a quad,
/// and is declared all the same).
macro_rules! presence_on {
    ($bg:expr) => {
        [
            ui("presence-online", $bg),
            ui("presence-idle", $bg),
            ui("presence-dnd", $bg),
            ui("presence-offline", $bg),
        ]
    };
}

/// The preview's frame, round every page.
const FRAME: Pair = decor("border-subtle", PAGE);

/// The avatar: the captions, the faces' initials on every hue, the outline, the block that
/// stands for a picture while it loads, and each presence on the page.
const AVATAR: [Pair; 15] = concat(
    &HUES,
    &concat::<8>(
        &presence_on!(PAGE),
        &[
            text("text-muted", PAGE),
            decor("border-strong", PAGE),
            decor("bg-control", PAGE),
            FRAME,
        ],
    ),
);

/// The presence mark on its own: on the page, the sidebar, a card, a menu and a selected row.
const PRESENCE: [Pair; 22] = concat(
    &concat::<8>(&presence_on!(PAGE), &presence_on!("bg-sidebar")),
    &concat::<14>(
        &concat::<12>(
            &concat::<8>(&presence_on!("bg-raised"), &presence_on!("bg-overlay")),
            &presence_on!("bg-selected"),
        ),
        &[text("text-muted", PAGE), FRAME],
    ),
);

/// The avatar stack: faces on their hues in rings of the page or a card, and the "+N" count.
const STACK: [Pair; 11] = concat(
    &HUES,
    &[
        text("text-muted", PAGE),
        text("text-secondary", PAGE),
        text("text-secondary", "bg-raised"),
        FRAME,
    ],
);

/// The avatar button: faces and their outline, the gutter's hover and pressed layers on the
/// page, its presence marks, and the focus ring.
const AVATAR_BUTTON: [Pair; 16] = concat(
    &HUES,
    &concat::<9>(
        &presence_on!(PAGE),
        &[
            text("text-muted", PAGE),
            decor("border-strong", PAGE),
            decor("bg-hover", PAGE),
            decor("bg-pressed", PAGE),
            FRAME,
        ],
    ),
);

/// The rail's tiles, on the rail's colour: a workspace's initials on its hue or the accent,
/// the glyph tiles at rest, hovered and pressed, the edges and the focus ring, the badge in its
/// ring.
const RAIL_TILE: [Pair; 17] = concat(
    &HUES,
    &[
        text("text-muted", PAGE),
        text("text-on-accent", "accent-solid"),
        ui("text-secondary", "bg-rail"),
        ui("text-primary", "bg-hover@bg-rail"),
        ui("text-primary", "bg-pressed@bg-rail"),
        decor("border-strong", "bg-rail"),
        ui("focus-ring", "bg-rail"),
        ui("badge-bg", "bg-rail"),
        text("badge-text", "badge-bg"),
        FRAME,
    ],
);

/// People, marks and labels, by registry name.
pub const PAIRS: &[(&str, &[Pair])] = &[
    ("Avatar", &AVATAR),
    ("Presence", &PRESENCE),
    ("Avatar stack", &STACK),
    ("Avatar button", &AVATAR_BUTTON),
    ("Rail tile", &RAIL_TILE),
    (
        "Tag",
        &[
            text("text-muted", PAGE),
            // Neutral on the page and on a card; toned (accent and each status).
            text("text-secondary", "bg-control@bg-app"),
            text("text-secondary", "bg-control@bg-raised"),
            text("accent-text", "accent-subtle"),
            text("success-text", "success-bg"),
            text("warning-text", "warning-bg"),
            text("danger-text", "danger-bg"),
            text("info-text", "info-bg"),
            // A selected row: the neutral tag drops its fill.
            text("text-secondary", "bg-selected"),
            // The disabled ghost button and the disabled choice card beside "Coming soon".
            text("text-disabled", PAGE),
            text("text-disabled", "bg-raised"),
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Status",
        &[
            text("text-muted", PAGE),
            text("text-secondary", PAGE),
            // The dots: each status's solid, the accent's, and neutral's muted.
            ui("success-solid", PAGE),
            ui("warning-solid", PAGE),
            ui("danger-solid", PAGE),
            ui("info-solid", PAGE),
            ui("accent-solid", PAGE),
            ui("text-muted", PAGE),
            FRAME,
        ],
    ),
    (
        "Icon tile and monogram",
        &[
            text("text-muted", PAGE),
            // Icons on a neutral tile and on each tone's.
            ui("text-secondary", "bg-control@bg-app"),
            ui("info-text", "info-bg"),
            ui("success-text", "success-bg"),
            ui("warning-text", "warning-bg"),
            ui("danger-text", "danger-bg"),
            ui("accent-text", "accent-subtle"),
            // Monograms on their hues.
            text("text-on-avatar", "avatar-3"),
            text("text-on-avatar", "avatar-6"),
            FRAME,
        ],
    ),
    (
        "Chip",
        &[
            text("text-muted", PAGE),
            // Off, and removable, at rest.
            text("text-secondary", "bg-control@bg-app"),
            text("text-primary", "bg-control@bg-app"),
            // Hovered (bg-pressed in place of bg-control) and pressed (bg-hover over that).
            text("text-primary", "bg-pressed@bg-app"),
            text("text-primary", "bg-hover@bg-pressed@bg-app"),
            // On, at rest, and hovered or pressed.
            text("accent-text", "accent-subtle"),
            text("text-primary", "bg-pressed@accent-subtle"),
            // A chosen person's face.
            text("text-on-avatar", "avatar-1"),
            text("text-on-avatar", "avatar-2"),
            text("text-on-avatar", "avatar-3"),
            // Disabled.
            text("text-disabled", "bg-control@bg-app"),
            text("text-disabled", "accent-subtle"),
            // The edges: at rest, on, hovered, focused, disabled.
            decor("border-edge", PAGE),
            decor("accent-border", PAGE),
            decor("border-strong", PAGE),
            ui("focus-ring", PAGE),
            decor("border-subtle", PAGE),
        ],
    ),
    (
        "Reaction chip",
        &[
            text("text-muted", PAGE),
            // Others' at rest and pressed; the add chip's glyph at rest, hovered and pressed.
            text("text-secondary", "bg-raised"),
            text("text-secondary", "bg-pressed@bg-raised"),
            ui("text-muted", "bg-raised"),
            ui("text-primary", "bg-raised"),
            ui("text-primary", "bg-pressed@bg-raised"),
            // Yours at rest, hovered and pressed.
            text("accent-text", "accent-subtle"),
            text("text-primary", "accent-subtle"),
            text("text-primary", "bg-pressed@accent-subtle"),
            // Disabled.
            text("text-disabled", "bg-raised"),
            // The edges: others', yours, hovered, focused, disabled.
            decor("border-edge", PAGE),
            decor("accent-edge", PAGE),
            decor("border-strong", PAGE),
            decor("accent-solid", PAGE),
            ui("focus-ring", PAGE),
            decor("border-subtle", PAGE),
        ],
    ),
];
