//! The colour pairs of the message list's parts (S4, docs/04 §9.6): message rows (at rest, a
//! mention of you, yours sending, yours failed), their bodies (a spoiler hidden and shown), code blocks, reply quotes, link
//! cards, reactions and thread summaries, system rows, and the typing line. Kept apart so
//! `pairs.rs` stays short.
//!
//! The code block's copy icon is an icon button set for code (`IconButton::on_code`):
//! `code-muted` on `code-bg` at rest, `code-text` on `bg-hover` or `bg-pressed` over `code-bg`.

use super::{PAGE, Pair, decor, faded, text, ui};

/// Every row kind of the message list, as the preview stacks them.
const ROW: [Pair; 83] = [
    // Names, bodies, times, captions and links on the list.
    text("text-primary", PAGE),
    text("text-secondary", PAGE),
    text("text-muted", PAGE),
    text("accent-text", PAGE),
    // Mentions and inline code, on their pills.
    text("mention-pill-text", "mention-pill-bg"),
    text("code-inline-text", "code-inline-bg"),
    // A row that mentions you: its words, its time, its links and its bar.
    text("text-primary", "mention-bg"),
    text("text-secondary", "mention-bg"),
    text("text-muted", "mention-bg"),
    text("accent-text", "mention-bg"),
    ui("accent-solid", "mention-bg"),
    // Yours on its way: its words and the "Sending…" note.
    text("text-primary", "accent-subtle"),
    text("text-secondary", "accent-subtle"),
    text("text-muted", "accent-subtle"),
    // Yours failed: its words, the note and its links.
    text("text-primary", "danger-bg"),
    text("text-muted", "danger-bg"),
    text("danger-text", "danger-bg"),
    text("accent-text", "danger-bg"),
    // Faces: initials on every hue.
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
    // Their rims, on every hue.
    decor("border-edge", "avatar-1"),
    decor("border-edge", "avatar-2"),
    decor("border-edge", "avatar-3"),
    decor("border-edge", "avatar-4"),
    decor("border-edge", "avatar-5"),
    decor("border-edge", "avatar-6"),
    decor("border-edge", "avatar-7"),
    decor("border-edge", "avatar-8"),
    decor("border-edge", "avatar-9"),
    decor("border-edge", "avatar-10"),
    decor("border-edge", "avatar-11"),
    decor("border-edge", "avatar-12"),
    decor("border-edge", "avatar-13"),
    decor("border-edge", "avatar-14"),
    decor("border-edge", "avatar-15"),
    decor("border-edge", "avatar-16"),
    decor("border-edge", "avatar-self"),
    // A code block: its text and language (and the copy icon at rest), its edge and its leading
    // edge; the copy icon hovered and pressed.
    text("code-text", "code-bg"),
    text("code-muted", "code-bg"),
    ui("code-text", "bg-hover@code-bg"),
    ui("code-text", "bg-pressed@code-bg"),
    decor("border-subtle", PAGE),
    decor("border-strong", PAGE),
    // ... seen from inside: the edge on the block's fill, and over its leading edge.
    decor("border-subtle", "code-bg"),
    decor("border-strong", "code-bg"),
    decor("border-subtle", "border-strong"),
    // A link card: its site, title and description, and its edges at rest and hovered.
    text("text-primary", "bg-raised"),
    text("text-secondary", "bg-raised"),
    text("text-muted", "bg-raised"),
    decor("border-edge", PAGE),
    // ... and the chips' and card's edges seen from inside, on their raised fill.
    decor("border-edge", "bg-raised"),
    decor("border-subtle", "bg-raised"),
    decor("border-strong", "bg-raised"),
    // The reactions: others' chips at rest and pressed, the add chip's glyph.
    text("text-secondary", "bg-pressed@bg-raised"),
    ui("text-muted", "bg-raised"),
    ui("text-primary", "bg-raised"),
    ui("text-primary", "bg-pressed@bg-raised"),
    // Yours at rest, hovered and pressed.
    text("accent-text", "accent-subtle"),
    text("text-primary", "bg-pressed@accent-subtle"),
    // A full chip set's add chip, disabled.
    text("text-disabled", "bg-raised"),
    // The chips' edges: yours, focused.
    decor("accent-edge", PAGE),
    decor("accent-solid", PAGE),
    // ... seen from inside yours, and its ring of keyboard focus there.
    decor("accent-edge", "accent-subtle"),
    ui("focus-ring", "accent-subtle"),
    // The ring of keyboard focus, on the list and on a card.
    ui("focus-ring", PAGE),
    ui("focus-ring", "bg-raised"),
    // Plain links pressed (the reply quote, the thread summary, the send note's links); a
    // spoiler's words once shown, on its `bg-pressed` fill (hidden, they are drawn in the fill's
    // own colour: no words to read, its Tab stop says "Show spoiler").
    text("accent-text", "bg-pressed@bg-app"),
    text("text-primary", "bg-pressed@bg-app"),
];

/// The typing line: the names and the words, the dots in their wave (decorative: the words
/// say who is typing), and the preview's frame.
const TYPING: [Pair; 4] = [
    text("text-secondary", PAGE),
    text("text-muted", PAGE),
    faded("text-muted", PAGE),
    decor("border-subtle", PAGE),
];

pub const PAIRS: &[(&str, &[Pair])] = &[("Message row", &ROW), ("Typing indicator", &TYPING)];
