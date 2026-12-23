//! The colour pairs of people, marks and labels (K18, docs/04 §9.5's rail tiles, §9.6's
//! reaction chip, §9.7): avatars, presence, stacks, avatar buttons, rail tiles, tags, status
//! words, icon tiles, chips and reaction chips. Kept apart so `pairs.rs` stays short. Read with
//! the rest through [`super::declared`].

use super::join::concat;
use super::{PAGE, Pair, decor, ring_edge, text, ui};

/// Initials on every person hue (a preview's people are spread over the hues, and a person's
/// hue comes from a hash of their ID).
pub(super) const HUES: [Pair; 17] = [
    text("text-on-avatar", "avatar-1"),
    text("text-on-avatar", "avatar-2"),
    text("text-on-avatar", "avatar-3"),
    text("text-on-avatar", "avatar-4"),
    text("text-on-avatar", "avatar-5"),
    text("text-on-avatar", "avatar-6"),
    text("text-on-avatar", "avatar-7"),
    text("text-on-avatar", "avatar-8"),
    text("text-on-avatar", "avatar-9"),
    text("text-on-avatar", "avatar-10"),
    text("text-on-avatar", "avatar-11"),
    text("text-on-avatar", "avatar-12"),
    text("text-on-avatar", "avatar-13"),
    text("text-on-avatar", "avatar-14"),
    text("text-on-avatar", "avatar-15"),
    text("text-on-avatar", "avatar-16"),
    text("text-on-avatar", "avatar-self"),
];

/// The outline (`border-strong`, `line-avatar` where the identity draws one) seen from inside
/// a face or a workspace tile, on every hue: GPUI paints it over the fill.
pub(super) const OUTLINES: [Pair; 17] = [
    decor("border-strong", "avatar-1"),
    decor("border-strong", "avatar-2"),
    decor("border-strong", "avatar-3"),
    decor("border-strong", "avatar-4"),
    decor("border-strong", "avatar-5"),
    decor("border-strong", "avatar-6"),
    decor("border-strong", "avatar-7"),
    decor("border-strong", "avatar-8"),
    decor("border-strong", "avatar-9"),
    decor("border-strong", "avatar-10"),
    decor("border-strong", "avatar-11"),
    decor("border-strong", "avatar-12"),
    decor("border-strong", "avatar-13"),
    decor("border-strong", "avatar-14"),
    decor("border-strong", "avatar-15"),
    decor("border-strong", "avatar-16"),
    decor("border-strong", "avatar-self"),
];

/// A workspace tile's edge with keyboard focus, on every hue.
const RINGED: [Pair; 17] = [
    ring_edge("avatar-1"),
    ring_edge("avatar-2"),
    ring_edge("avatar-3"),
    ring_edge("avatar-4"),
    ring_edge("avatar-5"),
    ring_edge("avatar-6"),
    ring_edge("avatar-7"),
    ring_edge("avatar-8"),
    ring_edge("avatar-9"),
    ring_edge("avatar-10"),
    ring_edge("avatar-11"),
    ring_edge("avatar-12"),
    ring_edge("avatar-13"),
    ring_edge("avatar-14"),
    ring_edge("avatar-15"),
    ring_edge("avatar-16"),
    ring_edge("avatar-self"),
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

/// The avatar: the captions, the faces' initials on every hue, the outline (on the page and on
/// every hue), the block that stands for a picture while it loads, and each presence on the
/// page.
const AVATAR: [Pair; 42] = concat(
    &concat::<34>(&HUES, &OUTLINES),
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
const STACK: [Pair; 21] = concat(
    &HUES,
    &[
        text("text-muted", PAGE),
        text("text-secondary", PAGE),
        text("text-secondary", "bg-raised"),
        FRAME,
    ],
);

/// The avatar button: faces and their outline (on the page and on every hue), the gutter's
/// hover and pressed layers on the page, its presence marks, and the focus ring.
const AVATAR_BUTTON: [Pair; 43] = concat(
    &concat::<34>(&HUES, &OUTLINES),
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
/// ring. The edges seen from inside: a workspace tile's outline on its hue (and selected, on
/// the accent), a glyph tile's edge on its layers, and the focused edge on each fill. The badge
/// is a child of the tile, so GPUI paints the tile's edge over it where it covers the corner
/// (F-K25: the edge should pass under the badge). A workspace in its chosen grey: its initials
/// in `text-secondary` on `bg-control` over the rail, and its outline there.
const RAIL_TILE: [Pair; 68] = concat(
    &concat::<51>(&HUES, &concat::<34>(&OUTLINES, &RINGED)),
    &[
        text("text-muted", PAGE),
        text("text-on-accent", "accent-solid"),
        ui("text-secondary", "bg-rail"),
        ui("text-primary", "bg-hover@bg-rail"),
        ui("text-primary", "bg-pressed@bg-rail"),
        decor("border-strong", "bg-rail"),
        decor("border-strong", "accent-solid"),
        decor("border-strong", "bg-hover@bg-rail"),
        decor("border-strong", "bg-pressed@bg-rail"),
        decor("border-strong", "badge-bg"),
        ui("focus-ring", "bg-rail"),
        ring_edge("accent-solid"),
        ui("badge-bg", "bg-rail"),
        text("badge-text", "badge-bg"),
        text("text-secondary", "bg-control@bg-rail"),
        decor("border-strong", "bg-control@bg-rail"),
        FRAME,
    ],
);

/// The channel header's Members button: faces on their hues in rings of the page or of its
/// `bg-selected` fill while on, the count (and `users` before the faces are known) in
/// `text-secondary` at rest and `accent-text` while on, and the captions.
const MEMBERS_BUTTON: [Pair; 22] = concat(
    &HUES,
    &[
        text("text-muted", PAGE),
        text("text-secondary", PAGE),
        text("text-secondary", "bg-selected"),
        text("accent-text", "bg-selected"),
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
    ("Members button", &MEMBERS_BUTTON),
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
            // Role tags: the dot of a role with no colour, and the preview's chosen ones
            // (`Admin`, `Moderator`), with the ring the high-contrast themes give a chosen one.
            decor("border-strong", "bg-control@bg-app"),
            decor("#e05a47", "bg-control@bg-app"),
            decor("#3b82f6", "bg-control@bg-app"),
            decor("border-strong", "#e05a47"),
            decor("border-strong", "#3b82f6"),
            // The disabled ghost button and the disabled choice card beside "Coming soon",
            // and the card's edge (seen from inside too).
            text("text-disabled", PAGE),
            text("text-disabled", "bg-raised"),
            decor("border-subtle", PAGE),
            decor("border-subtle", "bg-raised"),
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
            // Monograms on their hues, and a workspace's in its chosen grey.
            text("text-on-avatar", "avatar-3"),
            text("text-on-avatar", "avatar-6"),
            text("text-secondary", "bg-control@bg-app"),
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
            // ... seen from inside, on each fill: off and removable at rest, hovered and
            // pressed; on at rest, and hovered or pressed; focused; disabled.
            decor("border-edge", "bg-control@bg-app"),
            decor("border-strong", "bg-pressed@bg-app"),
            decor("border-strong", "bg-hover@bg-pressed@bg-app"),
            decor("accent-border", "accent-subtle"),
            decor("border-strong", "bg-pressed@accent-subtle"),
            ring_edge("bg-control@bg-app"),
            ring_edge("accent-subtle"),
            decor("border-subtle", "bg-control@bg-app"),
            decor("border-subtle", "accent-subtle"),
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
            // ... seen from inside, on each fill: others' at rest, hovered and pressed; yours
            // at rest (accent-edge) and hovered or pressed (accent-solid: an edge at rest and
            // under the pointer is decorative, the fill and the count mark yours, docs/04
            // §2.3); focused; disabled.
            decor("border-edge", "bg-raised"),
            decor("border-strong", "bg-raised"),
            decor("border-strong", "bg-pressed@bg-raised"),
            decor("accent-edge", "accent-subtle"),
            decor("accent-solid", "accent-subtle"),
            decor("accent-solid", "bg-pressed@accent-subtle"),
            ring_edge("bg-raised"),
            ring_edge("accent-subtle"),
            decor("border-subtle", "bg-raised"),
        ],
    ),
];
