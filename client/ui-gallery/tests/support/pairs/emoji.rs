//! The colour pairs of emoji (K20, docs/04 §8.8): the animated emoji, the reaction burst and
//! the emoji picker. Emoji themselves are pictures (sprites, not quads), so they add no pair.
//! Read with the rest through [`super::declared`].

use super::{PAGE, Pair, decor, text, ui};

/// A secondary button on the page (the previews' Play buttons): its text at rest, hovered and
/// pressed, its edge (on the page and seen from inside, on its fill) and the keyboard's ring;
/// and the preview's frame, round every page.
const PLAY: [Pair; 7] = [
    text("text-primary", "bg-raised"),
    text("text-primary", "bg-hover@bg-raised"),
    text("text-primary", "bg-pressed@bg-raised"),
    decor("border-strong", PAGE),
    ui("focus-ring", PAGE),
    decor("border-subtle", PAGE),
    decor("border-strong", "bg-raised"),
];

/// The Play button, and the script test line (docs/04 §3.4) on the page.
const ANIMATED: [Pair; 8] = [
    PLAY[0],
    PLAY[1],
    PLAY[2],
    PLAY[3],
    PLAY[4],
    PLAY[5],
    PLAY[6],
    text("text-primary", PAGE),
];

/// The burst's dots around the emoji, and the Play button.
const BURST: [Pair; 8] = [
    PLAY[0],
    PLAY[1],
    PLAY[2],
    PLAY[3],
    PLAY[4],
    PLAY[5],
    PLAY[6],
    // The dots: decorative (the emoji and the chip say what happened).
    decor("accent-solid", PAGE),
];

/// The preview's reactions bar (the picker opens from its add chip). The open picker draws
/// `text-primary`, `text-secondary` and `text-muted` on `bg-overlay`, `bg-hover@bg-overlay`
/// cells with `focus-ring`, the chosen tone on `accent-subtle`, and the tabs' bar in
/// `accent-solid` on `bg-overlay`: all in `palette.py`'s checks.
const PICKER: [Pair; 14] = [
    // The row's caption.
    text("text-muted", PAGE),
    // Others' chips at rest and pressed; the add chip's glyph at rest, hovered and pressed.
    text("text-secondary", "bg-raised"),
    text("text-secondary", "bg-pressed@bg-raised"),
    ui("text-muted", "bg-raised"),
    ui("text-primary", "bg-raised"),
    ui("text-primary", "bg-pressed@bg-raised"),
    // Your chip after a pick, at rest and hovered.
    text("accent-text", "accent-subtle"),
    text("text-primary", "accent-subtle"),
    // The edges: others' (on the page and seen from inside), yours, hovered, focused; the
    // preview's frame.
    decor("border-edge", PAGE),
    decor("border-edge", "bg-raised"),
    decor("accent-edge", PAGE),
    decor("border-strong", PAGE),
    ui("focus-ring", PAGE),
    decor("border-subtle", PAGE),
];

pub const PAIRS: &[(&str, &[Pair])] = &[
    ("Animated emoji", &ANIMATED),
    ("Reaction burst", &BURST),
    ("Emoji picker", &PICKER),
];
