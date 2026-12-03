//! Bundled fonts (assets/fonts/README.md): registered once at startup.

use std::borrow::Cow;

use anyhow::{Context, Result};
use gpui::App;

use crate::typography::{MONO, SANS};

/// `(file name, bytes)` of every bundled font.
pub const FONTS: [(&str, &[u8]); 7] = [
    (
        "Inter-Regular.ttf",
        include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    ),
    (
        "Inter-Medium.ttf",
        include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    ),
    (
        "Inter-SemiBold.ttf",
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    ),
    (
        "Inter-Bold.ttf",
        include_bytes!("../assets/fonts/Inter-Bold.ttf"),
    ),
    // Italic and bold italic for the editor's italic mark (slice 1.4).
    (
        "Inter-Italic.ttf",
        include_bytes!("../assets/fonts/Inter-Italic.ttf"),
    ),
    (
        "Inter-BoldItalic.ttf",
        include_bytes!("../assets/fonts/Inter-BoldItalic.ttf"),
    ),
    (
        "JetBrainsMono-Regular.ttf",
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    ),
];

/// Licence texts shipped with the fonts (also in the app's notices).
pub const LICENCES: [(&str, &str); 2] = [
    ("Inter", include_str!("../assets/fonts/Inter-OFL.txt")),
    (
        "JetBrains Mono",
        include_str!("../assets/fonts/JetBrainsMono-OFL.txt"),
    ),
];

/// Registers the bundled fonts with GPUI's text system.
///
/// # Errors
/// If the platform text system rejects a font file.
pub fn register(cx: &App) -> Result<()> {
    cx.text_system()
        .add_fonts(
            FONTS
                .iter()
                .map(|(_, bytes)| Cow::Borrowed(*bytes))
                .collect(),
        )
        .context("registering the bundled fonts")
}

/// Families that should be available after [`register`] but are not.
#[must_use]
pub fn missing_families(cx: &App) -> Vec<&'static str> {
    let names = cx.text_system().all_font_names();
    [SANS, MONO]
        .into_iter()
        .filter(|family| !names.iter().any(|n| n == family))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_fonts_are_truetype_and_licensed() {
        for (name, bytes) in FONTS {
            assert_eq!(&bytes[..4], &[0, 1, 0, 0], "{name} is not a TrueType font");
            assert!(bytes.len() < 300_000, "{name} is not subset");
        }
        for (family, text) in LICENCES {
            assert!(text.contains("SIL Open Font License"), "{family}");
        }
    }
}
