//! Kizuna's own UI kit (ADR 024), built directly on GPUI.
//!
//! Slice 1.1: design tokens ([`tokens`]), themes that follow the OS ([`theme`]),
//! bundled fonts and the type ramp ([`typography`]), motion ([`motion`]), window
//! size classes ([`responsive`]), the WCAG contrast checker ([`contrast`]) and the
//! [`gallery`] that renders all of it. Views use these, never raw values.

pub mod contrast;
pub mod fonts;
pub mod gallery;
pub mod motion;
pub mod responsive;
pub mod theme;
pub mod tokens;
pub mod typography;

pub use responsive::SizeClass;
pub use theme::{ActiveTheme, Theme, ThemePreference};
pub use tokens::{Elevation, Variant};
pub use typography::TypographyExt;

use gpui::{App, KeyBinding, actions};

actions!(
    ui_kit,
    [
        /// Move keyboard focus to the next tab stop.
        FocusNext,
        /// Move keyboard focus to the previous tab stop.
        FocusPrev
    ]
);

/// Key bindings every Kizuna window shares (focus navigation).
#[must_use]
pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrev, None),
    ]
}

/// Sets the kit up: fonts, theme (following the OS), shared key bindings.
pub fn init(cx: &mut App) {
    theme::init(cx);
    cx.bind_keys(key_bindings());
}
