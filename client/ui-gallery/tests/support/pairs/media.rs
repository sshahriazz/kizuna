//! The colour pairs pictures draw (K22, docs/04 §9.10 "Image attachment"): the picture itself
//! is an image, not a fill, so only its hairline, its skeleton block and the notice of a
//! picture that couldn't load are colours.

use super::{PAGE, Pair, decor, text, ui};

pub const PAIRS: &[(&str, &[Pair])] = &[(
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
)];
