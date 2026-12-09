//! Kizuna's GPUI UI kit, v2 (docs/04): the theme generated from the design tokens for the three
//! identities (Matsuri, Washi, Sumi) × four themes × two densities, the bundled fonts, the type
//! ramp, window size classes, icons and tones; the press core and the traits every component
//! shares ([`press`], [`traits`], [`prelude`]); the component [`registry`] that drives the
//! Gallery (`client/ui-gallery`). Screens read tokens only, through `cx.theme()`;
//! nothing outside [`tokens`] knows which identity is active.

pub mod contrast;
pub mod fonts;
pub mod icon;
pub mod prelude;
pub mod press;
pub mod registry;
pub mod responsive;
pub mod theme;
pub mod tokens;
pub mod traits;
pub mod typography;

pub use theme::{ActiveTheme, Theme};
pub use typography::TypographyExt;

/// Sets the kit up: the theme for `preferences` and the shown identity's fonts. Call once at
/// startup, before the first window.
pub fn init(preferences: theme::Preferences, cx: &mut gpui::App) {
    theme::init(preferences, cx);
}
