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

/// The people picker: its search field ([`super::text_entry`]'s), those chosen as removable
/// chips (at rest, hovered, pressed, focused, and disabled while they are being added), the
/// line about the search and the refusals, and the people found, as a list box's options (the
/// chosen one's check, the current one on `bg-hover`), with faces on every hue; the Gallery's
/// frame.
const PEOPLE_PICKER: [Pair; 46] = [
    text("text-primary", PAGE),
    text("text-muted", PAGE),
    text("text-primary", "bg-sunken"),
    text("text-muted", "bg-sunken"),
    ui("text-muted", "bg-sunken"),
    ui("text-secondary", "bg-sunken"),
    ui("border-control", PAGE),
    ui("border-control", "bg-sunken"),
    ui("focus-ring", PAGE),
    text("text-primary", "bg-control@bg-app"),
    text("text-primary", "bg-pressed@bg-app"),
    text("text-primary", "bg-hover@bg-pressed@bg-app"),
    text("text-disabled", "bg-control@bg-app"),
    decor("border-edge", PAGE),
    decor("border-edge", "bg-control@bg-app"),
    decor("border-strong", PAGE),
    decor("border-strong", "bg-pressed@bg-app"),
    decor("border-strong", "bg-hover@bg-pressed@bg-app"),
    ring_edge("bg-control@bg-app"),
    decor("border-subtle", PAGE),
    decor("border-subtle", "bg-control@bg-app"),
    text("danger-text", PAGE),
    ui("danger-text", PAGE),
    // Someone found who is chosen, and the current one.
    text("text-primary", "bg-selected"),
    text("text-primary", "bg-hover@bg-app"),
    text("text-muted", "bg-hover@bg-app"),
    ui("text-muted", "bg-app"),
    ui("text-primary", "bg-hover@bg-app"),
    text("text-on-avatar", "avatar-self"),
    text("text-primary", "bg-overlay"),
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
];

pub const PAIRS: &[(&str, &[Pair])] = &[
    ("Select", &SELECT),
    ("Menu", &MENU),
    ("List box", &LIST_BOX),
    ("People picker", &PEOPLE_PICKER),
];
