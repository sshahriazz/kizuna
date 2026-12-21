//! Settings → Appearance's choices and the changes they send (docs/04 §0 *Preferences*, §11.1;
//! slice 3.6): the identity (Matsuri, the default, Washi and Sumi, all built in), the mode, the
//! contrast, the density and the text size; and the keybindings' changes (Settings →
//! Keybindings). What shows is the host's (the kit's theme); these are the words, the options
//! in order and the patches the server keeps.

use kizuna_client_core::backend::PreferencesPatch;
use kizuna_client_core::backend::preferences::{Contrast, Density, Identity, Mode};

use super::words;

/// The identities, in the picker's order, with a line about each (docs/design/identity).
pub const IDENTITIES: [(Identity, &str, &str); 3] = [
    (
        Identity::Matsuri,
        "Matsuri",
        "Expressive and playful: fuchsia, chunky outlines, springs.",
    ),
    (
        Identity::Washi,
        "Washi",
        "Warm and friendly: paper neutrals, soft shadows, room to breathe.",
    ),
    (
        Identity::Sumi,
        "Sumi",
        "Precise and technical: graphite, signal orange, instant motion.",
    ),
];

/// Light, dark or the OS's, in the segmented control's order.
pub const MODES: [(Mode, &str); 3] = [
    (Mode::System, words::SYSTEM),
    (Mode::Light, words::LIGHT),
    (Mode::Dark, words::DARK),
];

/// Contrast, in order.
pub const CONTRASTS: [(Contrast, &str); 3] = [
    (Contrast::System, words::SYSTEM),
    (Contrast::Standard, words::STANDARD),
    (Contrast::High, words::HIGH),
];

/// Density, in order.
pub const DENSITIES: [(Density, &str); 2] = [
    (Density::Comfortable, words::COMFORTABLE),
    (Density::Compact, words::COMPACT),
];

/// The text size's five steps (docs/04 §11.1: 90–130 %), in percent.
pub const TEXT_SIZES: [u32; 5] = [90, 100, 110, 120, 130];

/// A text size's option label: "110 %".
#[must_use]
pub fn text_size_label(percent: u32) -> String {
    format!("{percent} %")
}

/// The step nearest `percent`.
#[must_use]
pub fn text_size_index(percent: u32) -> usize {
    TEXT_SIZES
        .iter()
        .enumerate()
        .min_by_key(|(_, p)| p.abs_diff(percent))
        .map_or(1, |(i, _)| i)
}

fn patch(set: impl FnOnce(&mut PreferencesPatch)) -> PreferencesPatch {
    let mut patch = PreferencesPatch::default();
    set(&mut patch);
    patch
}

/// The change that picks `identity`.
#[must_use]
pub fn set_identity(identity: Identity) -> PreferencesPatch {
    patch(|p| p.set.0.identity = Some(i32::from(identity)))
}

/// The change that picks `mode`.
#[must_use]
pub fn set_mode(mode: Mode) -> PreferencesPatch {
    patch(|p| p.set.0.mode = Some(i32::from(mode)))
}

/// The change that picks `contrast`.
#[must_use]
pub fn set_contrast(contrast: Contrast) -> PreferencesPatch {
    patch(|p| p.set.0.contrast = Some(i32::from(contrast)))
}

/// The change that picks `density`.
#[must_use]
pub fn set_density(density: Density) -> PreferencesPatch {
    patch(|p| p.set.0.density = Some(i32::from(density)))
}

/// The change that sets the text size to `percent` (90 to 130).
#[must_use]
pub fn set_text_size(percent: u32) -> PreferencesPatch {
    patch(|p| p.set.0.text_size_percent = Some(percent))
}

/// The change that puts the text size back to the default (⌘0): the OS size where it has
/// one for apps, on every device.
#[must_use]
pub fn default_text_size() -> PreferencesPatch {
    PreferencesPatch {
        reset_text_size: true,
        ..PreferencesPatch::default()
    }
}

/// The change that rebinds shortcut `id` to `keys` (GPUI keystrokes, "secondary-k").
#[must_use]
pub fn set_keys(id: &str, keys: &str) -> PreferencesPatch {
    patch(|p| {
        p.set.0.keybindings.insert(id.to_owned(), keys.to_owned());
    })
}

/// The change that puts shortcuts `ids` back to their defaults.
#[must_use]
pub fn reset_keys(ids: Vec<String>) -> PreferencesPatch {
    PreferencesPatch {
        reset_keybindings: ids,
        ..PreferencesPatch::default()
    }
}
