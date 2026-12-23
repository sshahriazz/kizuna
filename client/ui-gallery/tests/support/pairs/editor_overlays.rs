//! The pairs the rich editor's own overlays draw (K8b, docs/04 §9.3): the `/` and `@` lists
//! and the selection toolbar, held still. Kept apart so `pairs.rs` stays short. The context
//! menu is a K15 menu ("Menu") and the link dialog a popover with a form field, so they add
//! nothing here.

use super::{PAGE, Pair, decor, text, ui};

/// The `/` and `@` lists on their menu surface: the captions and the Gallery's frame on the
/// page; the surface's edge (`border-strong` in high contrast); the options, their usernames,
/// keys and group headings; the commands' icons (in the label's colour); the highlighted option
/// (`bg-hover`) with its icon and its second line or keys; the people's avatars on every hue.
const PICKERS: [Pair; 29] = [
    text("text-muted", PAGE),
    decor("border-subtle", PAGE),
    decor("border-edge", PAGE),
    decor("border-edge", "bg-overlay"),
    decor("border-strong", PAGE),
    decor("border-strong", "bg-overlay"),
    text("text-primary", "bg-overlay"),
    text("text-muted", "bg-overlay"),
    text("text-primary", "bg-hover@bg-overlay"),
    text("text-muted", "bg-hover@bg-overlay"),
    ui("text-primary", "bg-overlay"),
    ui("text-primary", "bg-hover@bg-overlay"),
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

/// The selection toolbar on its overlay surface: the caption and the Gallery's frame on the
/// page; the toolbar's `border-strong` edge, seen from inside on its surface and, at its end,
/// over the first tool when it is on (GPUI paints the edge after the tools); tools at rest
/// (the link icon too), hovered, pressed, on (bold) and with the focus ring.
const SELECTION_TOOLBAR: [Pair; 12] = [
    text("text-muted", PAGE),
    decor("border-subtle", PAGE),
    decor("border-strong", PAGE),
    decor("border-strong", "bg-overlay"),
    decor("border-strong", "bg-selected"),
    text("text-muted", "bg-overlay"),
    ui("text-muted", "bg-overlay"),
    text("text-primary", "bg-hover@bg-overlay"),
    ui("text-primary", "bg-hover@bg-overlay"),
    text("text-primary", "bg-pressed@bg-overlay"),
    text("accent-text", "bg-selected"),
    ui("focus-ring", "bg-overlay"),
];

pub const PAIRS: &[(&str, &[Pair])] = &[
    ("Editor pickers", &PICKERS),
    ("Selection toolbar", &SELECTION_TOOLBAR),
];
