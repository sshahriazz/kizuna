//! The design tokens (docs/design/design-tokens.json v2) as Rust data.
//!
//! `generated/` is written by the token generator (`tests/tokens_generated.rs`) from the JSON
//! and checked against it on every test run; this module holds the hand-written types it fills.
//! Views never read this module: they read the resolved [`crate::theme::Theme`].

mod generated;
mod types;

pub use generated::*;
pub use types::*;

/// A colour as `0xRRGGBBAA` (8-bit sRGB, straight alpha), as the JSON writes it.
pub type Hex = u32;

/// One of the four themes of every identity (`themes` in the JSON).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Variant {
    Light,
    Dark,
    HighContrastLight,
    HighContrastDark,
}

impl Variant {
    /// In the JSON's order, which is also the order of every per-theme array.
    pub const ALL: [Self; 4] = [
        Self::Light,
        Self::Dark,
        Self::HighContrastLight,
        Self::HighContrastDark,
    ];

    /// The theme's index in per-theme arrays.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The JSON's id (`"high-contrast-dark"`).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::HighContrastLight => "high-contrast-light",
            Self::HighContrastDark => "high-contrast-dark",
        }
    }

    #[must_use]
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark | Self::HighContrastDark)
    }

    #[must_use]
    pub const fn is_high_contrast(self) -> bool {
        matches!(self, Self::HighContrastLight | Self::HighContrastDark)
    }

    /// The theme for a resolved mode and contrast (`preferences.theme_of`).
    #[must_use]
    pub const fn of(dark: bool, high_contrast: bool) -> Self {
        match (dark, high_contrast) {
            (false, false) => Self::Light,
            (true, false) => Self::Dark,
            (false, true) => Self::HighContrastLight,
            (true, true) => Self::HighContrastDark,
        }
    }
}

/// Comfortable (the default) or compact: only space and size change (docs/04 §6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

impl Density {
    pub const ALL: [Self; 2] = [Self::Comfortable, Self::Compact];

    /// The density's index in per-density arrays.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }
}
