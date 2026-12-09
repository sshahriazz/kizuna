//! The active theme, held app-wide: the person's preferences, the OS signals, the font-size
//! setting and whether motion is zeroed (tests). Any change rebuilds the theme once and redraws
//! every window once (docs/04 §0: changing any of these is one redraw); a change that leaves
//! the theme as it was redraws nothing.

use std::sync::Arc;

use gpui::{App, Global, Subscription, Window, WindowAppearance};

use super::{OsAppearance, Preferences, Theme, clamp_text_scale};
use crate::fonts;

struct ThemeState {
    preferences: Preferences,
    os: OsAppearance,
    text_scale: f32,
    motion_zeroed: bool,
    /// Shared, so a builder holding the theme clones a refcount, not the theme.
    theme: Arc<Theme>,
}

impl Global for ThemeState {}

impl ThemeState {
    fn build(&self) -> Theme {
        let theme = Theme::new(
            self.preferences.shown_identity(),
            self.preferences.variant(self.os),
            self.preferences.density,
            self.text_scale,
        );
        if self.motion_zeroed {
            Theme {
                motion: theme.motion.zeroed(),
                ..theme
            }
        } else {
            theme
        }
    }
}

/// Sets up the theme for `preferences` under the OS appearance now, and registers the shown
/// identity's fonts. Call once at startup, before the first window.
pub fn init(preferences: Preferences, cx: &mut App) {
    let os = OsAppearance::of(cx.window_appearance(), false);
    let state = ThemeState {
        preferences,
        os,
        text_scale: 1.0,
        motion_zeroed: false,
        theme: Arc::new(Theme::new(
            preferences.shown_identity(),
            preferences.variant(os),
            preferences.density,
            1.0,
        )),
    };
    cx.set_global(state);
    register_fonts(cx);
}

/// Reads the active theme: `cx.theme()`. Keep it with `Arc::clone` (a refcount), never by
/// cloning the theme.
pub trait ActiveTheme {
    fn theme(&self) -> &Arc<Theme>;
}

impl ActiveTheme for App {
    /// # Panics
    /// If [`init`] has not run.
    fn theme(&self) -> &Arc<Theme> {
        &self.global::<ThemeState>().theme
    }
}

/// The person's current appearance preferences.
#[must_use]
pub fn preferences(cx: &App) -> Preferences {
    cx.global::<ThemeState>().preferences
}

/// The font-size setting, 0.9–1.3.
#[must_use]
pub fn text_scale(cx: &App) -> f32 {
    cx.global::<ThemeState>().text_scale
}

/// Applies new preferences (a choice in Settings → Appearance, or a sync from another device).
pub fn set_preferences(preferences: Preferences, cx: &mut App) {
    cx.global_mut::<ThemeState>().preferences = preferences;
    register_fonts(cx);
    update(cx, |_| {});
}

/// The OS appearance changed (light or dark).
pub fn set_system_appearance(appearance: WindowAppearance, cx: &mut App) {
    update(cx, |state| {
        state.os = OsAppearance::of(appearance, state.os.increase_contrast);
    });
}

/// The OS increase-contrast setting changed.
pub fn set_increase_contrast(on: bool, cx: &mut App) {
    update(cx, |state| state.os.increase_contrast = on);
}

/// The font-size setting changed; clamped to 90–130 % (a value that isn't a number is 100 %).
pub fn set_text_scale(scale: f32, cx: &mut App) {
    update(cx, |state| state.text_scale = clamp_text_scale(scale));
}

/// Zeroes every duration and delay and snaps springs (tests), or restores them.
pub fn set_motion_zeroed(zeroed: bool, cx: &mut App) {
    update(cx, |state| state.motion_zeroed = zeroed);
}

/// Follows `window`'s OS appearance from now on.
pub fn observe_system_appearance(window: &Window) -> Subscription {
    window.observe_window_appearance(|window, cx| set_system_appearance(window.appearance(), cx))
}

fn update(cx: &mut App, change: impl FnOnce(&mut ThemeState)) {
    let state = cx.global_mut::<ThemeState>();
    change(state);
    let theme = state.build();
    if theme != *state.theme {
        state.theme = Arc::new(theme);
        cx.refresh_windows();
    }
}

fn register_fonts(cx: &mut App) {
    let identity = cx.global::<ThemeState>().preferences.shown_identity();
    if let Err(error) = fonts::register(identity, cx) {
        // The OS fallback still draws text; a missing face is visible, not fatal.
        log::error!("registering {identity:?}'s fonts failed: {error:#}");
    }
}
