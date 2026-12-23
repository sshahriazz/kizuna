//! The colour pairs of the composer (S5, docs/04 §9.3 "Composer" and "Upload tile"): the
//! raised frame and its field, the reply and edit bars, the tool row with send and Save, the
//! status text, the attachment tray's tiles, the card over dropped files, and the read-only strip. Kept apart so `pairs.rs`
//! stays short.
//!
//! On the sunken tile the uploading bar fills with `accent-text` and the "Try again" link keeps
//! `bg-hover` pressed (docs/04 §10.3): `accent-solid` on the track and `accent-text` on
//! `bg-pressed` there miss their minimums in one identity's light theme.

use super::{PAGE, Pair, decor, text, ui};

const COMPOSER: &[Pair] = &[
    // The captions, on the page.
    text("text-muted", PAGE),
    // The frame on the pane, its edge, and the keyboard's ring and edge with focus in it.
    ui("border-control", PAGE),
    ui("border-control", "bg-raised"),
    ui("focus-ring", PAGE),
    ui("focus-ring", "bg-raised"),
    // The field's text and placeholder, the bars' words and name, the status text.
    text("text-primary", "bg-raised"),
    text("text-secondary", "bg-raised"),
    text("text-muted", "bg-raised"),
    // The tools and the bars' x at rest, hovered and pressed; disabled (Add).
    text("text-primary", "bg-hover@bg-raised"),
    text("text-primary", "bg-pressed@bg-raised"),
    text("text-disabled", "bg-raised"),
    // Send and Save, at rest and under the pointer; send with nothing to send.
    text("text-on-accent", "accent-solid"),
    text("text-on-accent", "accent-solid-hover"),
    ui("accent-solid", "bg-raised"),
    decor("accent-solid-hover", "bg-raised"),
    text("text-disabled", "bg-control@bg-raised"),
    // Send and Save's own edge: the fill's colour (at rest and under the pointer), or the
    // subtle disabled edge round send's sunken fill (decoration, docs/04 §2.3).
    decor("accent-solid", "accent-solid"),
    decor("accent-solid-hover", "accent-solid-hover"),
    decor("border-subtle", "bg-control@bg-raised"),
    // The bars' rule and the tool row's divider.
    decor("border-subtle", "bg-raised"),
    // An upload tile: its fill and edge in the frame, its name, detail and "Try again".
    text("text-primary", "bg-sunken"),
    text("text-secondary", "bg-sunken"),
    text("text-muted", "bg-sunken"),
    text("accent-text", "bg-sunken"),
    decor("border-subtle", "bg-sunken"),
    // A failed tile: its words and icon, its bar's fill where it stopped.
    text("danger-text", "bg-sunken"),
    ui("danger-text", "bg-control@bg-sunken"),
    // The tile's kind: file or photo on info's fill.
    ui("info-text", "info-bg"),
    // "Try again" hovered and pressed (it keeps bg-hover pressed).
    text("accent-text", "bg-hover@bg-sunken"),
    // The tile's x hovered and pressed, and its ring and the link's.
    text("text-primary", "bg-hover@bg-sunken"),
    text("text-primary", "bg-pressed@bg-sunken"),
    ui("focus-ring", "bg-sunken"),
    // The card over the pane while files are dragged on it: its fill, edge, icon and words
    // (where files can't go, the sunken fill's above).
    decor("accent-subtle", PAGE),
    ui("accent-text", "accent-subtle"),
    text("text-primary", "accent-subtle"),
    // The uploading bar: its track, and its fill (accent-text on the sunken ground).
    decor("bg-control", "bg-sunken"),
    ui("accent-text", "bg-control@bg-sunken"),
    // The read-only strip on the pane: its edge (its eye and words are the tile's pairs).
    decor("border-subtle", PAGE),
    // The text editor's own marks, should a field hold them: mentions and inline code.
    text("mention-pill-text", "mention-pill-bg"),
    text("code-inline-text", "code-inline-bg"),
    text("code-text", "code-bg"),
    decor("border-strong", "bg-raised"),
    text("accent-text", "bg-raised"),
];

pub const PAIRS: &[(&str, &[Pair])] = &[("Composer", COMPOSER)];
