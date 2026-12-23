//! The colour pairs pictures draw (K22, docs/04 §9.10 "Image attachment"): the picture itself
//! is an image, not a fill, so only its hairline, its skeleton block and the notice of a
//! picture that couldn't load are colours. A message's files (docs/04 §9.6 "Attachments"): the
//! image grid's corner Download and name badge, the file card on its raised fill, and the block
//! holding both.

use super::{PAGE, Pair, decor, text, ui};

/// A grid's pictures, their Preview and Download in the corner, the name badge and the line under one.
const IMAGE_GRID: &[Pair] = &[
    // The captions, on the page.
    text("text-muted", PAGE),
    // Each picture's hairline and its skeleton block (as a Picture's), and the edge under the
    // pointer.
    decor("border-subtle", PAGE),
    decor("bg-control", PAGE),
    decor("border-strong", PAGE),
    // The corner Download on its raised plate: at rest, hovered, pressed, and its ring; the
    // plate's edge.
    text("text-secondary", "bg-raised"),
    text("text-primary", "bg-hover@bg-raised"),
    text("text-primary", "bg-pressed@bg-raised"),
    ui("focus-ring", "bg-raised"),
    decor("border-edge", PAGE),
    decor("border-edge", "bg-raised"),
    // The name badge (decorative: the picture's label says the name) on its control fill.
    text("text-secondary", "bg-control@bg-app"),
    // The bar while its file comes (for a preview, or saved): the fill on its track.
    ui("accent-solid", "bg-control@bg-app"),
    // Under a saved or failed one: where it went or why, its Show in Finder or Try again, the
    // link's ring.
    text("text-muted", PAGE),
    text("danger-text", PAGE),
    ui("danger-text", PAGE),
    text("accent-text", PAGE),
    text("accent-text", "bg-pressed@bg-app"),
    ui("focus-ring", PAGE),
];

/// A file card: its raised fill and edge (hovered: border-strong), the tile, the name and the
/// line under it, the Download (or Stop, Open) and its ring, the progress bar while saving.
const FILE_CARD: &[Pair] = &[
    // The captions and the preview's frame, on the page.
    text("text-muted", PAGE),
    decor("border-subtle", PAGE),
    decor("border-edge", PAGE),
    decor("border-strong", PAGE),
    decor("border-edge", "bg-raised"),
    decor("border-strong", "bg-raised"),
    text("text-primary", "bg-raised"),
    text("text-muted", "bg-raised"),
    text("danger-text", "bg-raised"),
    ui("danger-text", "bg-raised"),
    text("accent-text", "bg-raised"),
    // Its name or Open, a link, pressed on the card: accent-text on the card's pressed layer.
    text("accent-text", "bg-pressed@bg-raised"),
    // The file tile: its icon on info-bg; a poster's skeleton.
    decor("info-bg", "bg-raised"),
    ui("info-text", "info-bg"),
    decor("bg-control", "bg-raised"),
    decor("border-subtle", "bg-raised"),
    // The Download, Stop or Open at rest, hovered, pressed, and its ring; a video's Play,
    // disabled.
    text("text-secondary", "bg-raised"),
    text("text-primary", "bg-hover@bg-raised"),
    text("text-primary", "bg-pressed@bg-raised"),
    ui("focus-ring", "bg-raised"),
    text("text-disabled", "bg-raised"),
    // The progress bar's track and fill.
    decor("bg-control", "bg-raised"),
    ui("accent-solid", "bg-control@bg-raised"),
];

pub const PAIRS: &[(&str, &[Pair])] = &[
    ("Image grid", IMAGE_GRID),
    ("File card", FILE_CARD),
    // A grid, then a card: both of theirs.
    ("Attachments", ATTACHMENTS),
    (
        "Picture",
        &[
            // The captions, on the page.
            text("text-muted", PAGE),
            // An attachment's hairline, and the skeleton block while it loads.
            decor("border-subtle", PAGE),
            decor("bg-control", PAGE),
            // The notice: its words and photo icon on the well, its edge (seen from inside, on the
            // well), and its Small soft "Try
            // again" at rest, hovered (bg-pressed in its fill's place) and pressed (bg-hover over
            // that), and its ring on the well.
            text("text-secondary", "bg-sunken"),
            ui("text-muted", "bg-sunken"),
            decor("border-subtle", "bg-sunken"),
            text("text-primary", "bg-control@bg-sunken"),
            text("text-primary", "bg-pressed@bg-sunken"),
            text("text-primary", "bg-hover@bg-pressed@bg-sunken"),
            ui("focus-ring", "bg-sunken"),
        ],
    ),
];

/// The block: a grid's pairs and a card's.
const ATTACHMENTS: &[Pair] = &concat_pairs();

const fn concat_pairs() -> [Pair; IMAGE_GRID.len() + FILE_CARD.len()] {
    let mut out = [IMAGE_GRID[0]; IMAGE_GRID.len() + FILE_CARD.len()];
    let mut i = 0;
    while i < IMAGE_GRID.len() {
        out[i] = IMAGE_GRID[i];
        i += 1;
    }
    let mut j = 0;
    while j < FILE_CARD.len() {
        out[i + j] = FILE_CARD[j];
        j += 1;
    }
    out
}
