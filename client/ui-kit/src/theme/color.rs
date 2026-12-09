//! Token colours as GPUI colours.

use gpui::{Hsla, rgba};

use crate::tokens::Hex;

/// `0xRRGGBBAA` as a GPUI colour.
#[must_use]
pub fn hsla(hex: Hex) -> Hsla {
    rgba(hex).into()
}
