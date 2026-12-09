//! What a person chooses in Settings → Appearance (docs/04 §0, Preferences), and how it and
//! the OS signals become a theme (`preferences.theme_of`).

use gpui::WindowAppearance;

use crate::tokens::{Density, Identity, Variant};

/// Light, dark, or the OS appearance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

/// Standard, high, or the OS increase-contrast setting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Contrast {
    #[default]
    System,
    Standard,
    High,
}

/// The appearance a person chose (synced to their account).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Preferences {
    /// `None` until they pick one: then the default identity is shown, and nothing is stored.
    pub identity: Option<Identity>,
    pub mode: Mode,
    pub contrast: Contrast,
    pub density: Density,
}

/// What the OS says (the signals `System` follows).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct OsAppearance {
    pub dark: bool,
    pub increase_contrast: bool,
}

impl OsAppearance {
    /// GPUI's window appearance, with the increase-contrast setting.
    #[must_use]
    pub const fn of(appearance: WindowAppearance, increase_contrast: bool) -> Self {
        let dark = matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        Self {
            dark,
            increase_contrast,
        }
    }
}

impl Preferences {
    /// The identity shown: the chosen one, or the default.
    #[must_use]
    pub fn shown_identity(&self) -> Identity {
        self.identity.unwrap_or_default()
    }

    /// The theme shown under `os`: an explicit choice wins over the OS.
    #[must_use]
    pub const fn variant(&self, os: OsAppearance) -> Variant {
        let dark = match self.mode {
            Mode::System => os.dark,
            Mode::Light => false,
            Mode::Dark => true,
        };
        let high = match self.contrast {
            Contrast::System => os.increase_contrast,
            Contrast::Standard => false,
            Contrast::High => true,
        };
        Variant::of(dark, high)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_follows_the_os_and_explicit_choices_win() {
        let os = |dark, increase_contrast| OsAppearance {
            dark,
            increase_contrast,
        };
        let auto = Preferences::default();
        assert_eq!(auto.variant(os(false, false)), Variant::Light);
        assert_eq!(auto.variant(os(true, false)), Variant::Dark);
        assert_eq!(auto.variant(os(true, true)), Variant::HighContrastDark);
        let light = Preferences {
            mode: Mode::Light,
            contrast: Contrast::Standard,
            ..auto
        };
        assert_eq!(light.variant(os(true, true)), Variant::Light);
        let high = Preferences {
            contrast: Contrast::High,
            ..auto
        };
        assert_eq!(high.variant(os(false, false)), Variant::HighContrastLight);
    }

    #[test]
    fn an_unset_identity_shows_the_default() {
        assert_eq!(Preferences::default().shown_identity(), Identity::default());
        let sumi = Preferences {
            identity: Some(Identity::Sumi),
            ..Preferences::default()
        };
        assert_eq!(sumi.shown_identity(), Identity::Sumi);
    }

    #[test]
    fn vibrant_appearances_count_as_their_mode() {
        assert!(OsAppearance::of(WindowAppearance::VibrantDark, false).dark);
        assert!(!OsAppearance::of(WindowAppearance::VibrantLight, false).dark);
    }
}
