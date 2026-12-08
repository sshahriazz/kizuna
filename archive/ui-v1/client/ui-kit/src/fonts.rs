//! Bundled fonts (assets/fonts/README.md): registered once at startup.

use std::borrow::Cow;

use anyhow::{Context, Result};
use gpui::App;

use crate::typography::{MONO, SANS};

/// `(file name, deflated bytes)` of every bundled font (packed by build.rs;
/// [`unpacked`] gives the font files). Inter only off macOS, where UI text
/// is the system font.
const PACKED: &[(&str, &[u8])] = &[
    #[cfg(not(target_os = "macos"))]
    (
        "Inter-Regular.ttf",
        include_bytes!(concat!(env!("OUT_DIR"), "/Inter-Regular.ttf.z")),
    ),
    #[cfg(not(target_os = "macos"))]
    (
        "Inter-Medium.ttf",
        include_bytes!(concat!(env!("OUT_DIR"), "/Inter-Medium.ttf.z")),
    ),
    #[cfg(not(target_os = "macos"))]
    (
        "Inter-SemiBold.ttf",
        include_bytes!(concat!(env!("OUT_DIR"), "/Inter-SemiBold.ttf.z")),
    ),
    #[cfg(not(target_os = "macos"))]
    (
        "Inter-Bold.ttf",
        include_bytes!(concat!(env!("OUT_DIR"), "/Inter-Bold.ttf.z")),
    ),
    // Italic and bold italic for the editor's italic mark (slice 1.4).
    #[cfg(not(target_os = "macos"))]
    (
        "Inter-Italic.ttf",
        include_bytes!(concat!(env!("OUT_DIR"), "/Inter-Italic.ttf.z")),
    ),
    #[cfg(not(target_os = "macos"))]
    (
        "Inter-BoldItalic.ttf",
        include_bytes!(concat!(env!("OUT_DIR"), "/Inter-BoldItalic.ttf.z")),
    ),
    (
        "JetBrainsMono-Regular.ttf",
        include_bytes!(concat!(env!("OUT_DIR"), "/JetBrainsMono-Regular.ttf.z")),
    ),
];

/// `(file name, bytes)` of every bundled font, unpacked (a few ms).
///
/// # Panics
/// If build.rs packed a font badly (caught by the tests).
#[must_use]
pub fn unpacked() -> Vec<(&'static str, Vec<u8>)> {
    use std::io::Read as _;
    PACKED
        .iter()
        .map(|(name, packed)| {
            let mut bytes = Vec::with_capacity(packed.len() * 2);
            flate2::read::DeflateDecoder::new(*packed)
                .read_to_end(&mut bytes)
                .expect("bundled fonts are deflated by build.rs");
            (*name, bytes)
        })
        .collect()
}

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
            unpacked()
                .into_iter()
                .map(|(_, bytes)| Cow::Owned(bytes))
                .collect(),
        )
        .context("registering the bundled fonts")
}

/// Families that should be available after [`register`] but are not.
#[must_use]
pub fn missing_families(cx: &App) -> Vec<&'static str> {
    let names = cx.text_system().all_font_names();
    // The system font (macOS) is always there.
    [SANS, MONO]
        .into_iter()
        .filter(|family| !family.starts_with('.'))
        .filter(|family| !names.iter().any(|n| n == family))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_fonts_are_truetype_and_licensed() {
        let started = std::time::Instant::now();
        let fonts = unpacked();
        // Startup pays for this: keep it small.
        assert!(
            started.elapsed().as_millis() < 100,
            "unpacking took {:?}",
            started.elapsed()
        );
        for (name, bytes) in fonts {
            assert_eq!(&bytes[..4], &[0, 1, 0, 0], "{name} is not a TrueType font");
            assert!(bytes.len() < 300_000, "{name} is not subset");
        }
        for (family, text) in LICENCES {
            assert!(text.contains("SIL Open Font License"), "{family}");
        }
    }
}
