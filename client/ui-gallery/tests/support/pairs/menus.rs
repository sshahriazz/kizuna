//! The pairs menus, list boxes and selects draw (docs/04 §9.2 "Select", §9.9 "Menu"). Kept
//! apart from the other components' to keep each file short.

use super::{PAGE, Pair, decor, ring_edge, text, ui};

/// The select: a secondary button with its value, placeholder and chevron at rest, hovered
/// and pressed; its edge, an error's, the focus ring, and disabled, each on the page and seen
/// from inside (on its fill, and its layers); the captions.
const SELECT: [Pair; 19] = [
    text("text-muted", PAGE),
    text("text-primary", "bg-raised"),
    text("text-muted", "bg-raised"),
    text("text-primary", "bg-hover@bg-raised"),
    text("text-muted", "bg-hover@bg-raised"),
    text("text-primary", "bg-pressed@bg-raised"),
    text("text-muted", "bg-pressed@bg-raised"),
    decor("border-strong", PAGE),
    ui("danger-solid", PAGE),
    ui("focus-ring", PAGE),
    text("text-disabled", "bg-raised"),
    decor("border-subtle", PAGE),
    decor("border-strong", "bg-raised"),
    decor("border-strong", "bg-hover@bg-raised"),
    decor("border-strong", "bg-pressed@bg-raised"),
    ui("danger-solid", "bg-raised"),
    ring_edge("bg-raised"),
    decor("border-subtle", "bg-raised"),
    // A menu button's chevron, and the ghost trigger, on the page.
    text("text-secondary", PAGE),
];

/// A menu: the captions and the last choice on the page; the triggers (a secondary button and
/// a ghost one); the surface and its edge; rows at rest, highlighted or hovered, pressed and
/// with keyboard focus; destructive rows (they keep `bg-hover` pressed); disabled rows and the
/// separators; the preview's frame. Edges are seen from inside too: the secondary trigger's on
/// its fill, the surface's (`border-strong` in high contrast) on its own.
const MENU: [Pair; 21] = [
    text("text-muted", PAGE),
    text("text-primary", "bg-raised"),
    decor("border-strong", PAGE),
    decor("border-strong", "bg-raised"),
    text("text-secondary", PAGE),
    decor("border-edge", PAGE),
    decor("border-edge", "bg-overlay"),
    decor("border-strong", "bg-overlay"),
    text("text-primary", "bg-overlay"),
    text("text-muted", "bg-overlay"),
    text("text-primary", "bg-hover@bg-overlay"),
    text("text-muted", "bg-hover@bg-overlay"),
    text("text-primary", "bg-pressed@bg-overlay"),
    ui("focus-ring", "bg-overlay"),
    ui("focus-ring", "bg-hover@bg-overlay"),
    text("danger-text", "bg-overlay"),
    text("danger-text", "bg-hover@bg-overlay"),
    text("text-disabled", "bg-overlay"),
    decor("border-subtle", "bg-overlay"),
    ui("focus-ring", PAGE),
    decor("border-subtle", PAGE),
];

/// A list box on its menu surface: options, second lines and the check; the current option
/// (`bg-hover`) and its ring; a disabled option; the long list's scrollbar thumb; the
/// Gallery's frame around the preview.
const LIST_BOX: [Pair; 13] = [
    text("text-muted", PAGE),
    decor("border-edge", PAGE),
    decor("border-edge", "bg-overlay"),
    text("text-primary", "bg-overlay"),
    text("text-muted", "bg-overlay"),
    text("text-primary", "bg-hover@bg-overlay"),
    text("text-muted", "bg-hover@bg-overlay"),
    ui("focus-ring", "bg-hover@bg-overlay"),
    text("text-disabled", "bg-overlay"),
    decor("border-strong", "bg-overlay"),
    ui("text-muted", "bg-overlay"),
    ui("focus-ring", "bg-overlay"),
    decor("border-subtle", PAGE),
];

pub const PAIRS: &[(&str, &[Pair])] = &[
    ("Select", &SELECT),
    ("Menu", &MENU),
    ("List box", &LIST_BOX),
];
