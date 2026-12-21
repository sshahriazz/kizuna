//! The accessibility settings the UI follows (docs/04 §11.1), and how they reach the theme and
//! GPUI:
//!
//! | Setting | From | Reaches |
//! |---|---|---|
//! | Reduce motion | the OS, or the person's own (Settings → Accessibility, synced) | `cx.set_reduce_motion`: on if either asks |
//! | Increase contrast | the OS | `theme::set_increase_contrast`: contrast *System* turns high-contrast; *Standard* or *High* win (§0) |
//! | Text size, 90–130 % | the OS size where it has one for apps, or the person's own (⌘+ ⌘− ⌘0, Settings → Appearance) | `theme::set_text_scale`: the theme rebuilds its ramp |
//! | Always show focus rings | the person's own (Settings → Accessibility, synced) | every ring in the kit ([`crate::focus::rings_shown`]): after a click too, not only from the keyboard |
//! | Underline links | the person's own (Settings → Accessibility, synced) | every link in the kit ([`crate::link::underlined_at_rest`]): underlined at rest, not only in running text |
//!
//! The person's own contrast choice is the theme's `Preferences::contrast`, not a setting here.
//! Reduce transparency isn't read: nothing in Kizuna is see-through (§11.1).
//!
//! Every change rebuilds the theme at most once and redraws each window once (cached views
//! included, as a ring or an underline may be anywhere); a change that leaves everything as it
//! was redraws nothing.

use gpui::{App, Context, Global, Subscription, Window};

use crate::shortcuts::actions::{TextBigger, TextReset, TextSmaller};
use crate::theme::{self, clamp_text_scale};

/// One ⌘+ or ⌘− step of the text size (§11.1).
pub const TEXT_SCALE_STEP: f32 = 0.1;

/// The accessibility settings read from the OS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OsPrefs {
    pub reduce_motion: bool,
    pub increase_contrast: bool,
    /// The OS text size for apps, as a factor (1.0 where the OS has none).
    pub text_scale: f32,
}

impl Default for OsPrefs {
    fn default() -> Self {
        Self {
            reduce_motion: false,
            increase_contrast: false,
            text_scale: 1.0,
        }
    }
}

/// What the UI currently follows.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Prefs {
    pub os: OsPrefs,
    /// The person's own text size; `None` follows the OS.
    pub text_scale_override: Option<f32>,
    /// The person asked for reduced motion in the app (on top of the OS).
    pub reduce_motion: bool,
    /// Focus rings show after a click too, not only when focus came from the keyboard.
    pub focus_rings: bool,
    /// Every link is underlined at rest, not only links in running text.
    pub underline_links: bool,
}

impl Prefs {
    /// The text size in effect, within 90–130 %.
    #[must_use]
    pub fn text_scale(&self) -> f32 {
        clamp_text_scale(self.text_scale_override.unwrap_or(self.os.text_scale))
    }

    /// Whether motion is reduced: the OS or the person asks for it.
    #[must_use]
    pub const fn reduces_motion(&self) -> bool {
        self.os.reduce_motion || self.reduce_motion
    }
}

/// Reads the OS settings (registered by the app; [`super::use_os_settings`] on macOS).
pub type PrefsSource = fn(&App) -> OsPrefs;

struct State {
    prefs: Prefs,
    source: Option<PrefsSource>,
}

impl Global for State {}

/// The current settings (the defaults before the kit's `init`).
#[must_use]
pub fn prefs(cx: &App) -> Prefs {
    cx.try_global::<State>()
        .map(|s| s.prefs)
        .unwrap_or_default()
}

/// Sets the settings up with GPUI's own OS text size, wires ⌘+ ⌘− ⌘0, and follows OS text
/// size changes. The kit's `init` calls it, after the theme's; a second call does nothing.
pub(crate) fn init(cx: &mut App) {
    if cx.has_global::<State>() {
        return;
    }
    let os = OsPrefs {
        text_scale: cx.text_scale_factor(),
        ..OsPrefs::default()
    };
    cx.set_global(State {
        prefs: Prefs {
            os,
            ..Prefs::default()
        },
        source: None,
    });
    apply(cx);
    cx.on_action(|_: &TextBigger, cx: &mut App| step_text_scale(1, cx));
    cx.on_action(|_: &TextSmaller, cx: &mut App| step_text_scale(-1, cx));
    cx.on_action(|_: &TextReset, cx: &mut App| set_text_scale(None, cx));
    cx.on_text_scale_factor_change(refresh_os_prefs).detach();
}

fn update(cx: &mut App, change: impl FnOnce(&mut Prefs)) {
    let Some(state) = cx.try_global::<State>() else {
        log::warn!("accessibility settings changed before the kit's init; ignored");
        return;
    };
    let mut prefs = state.prefs;
    change(&mut prefs);
    if prefs != state.prefs {
        let drawn = (state.prefs.focus_rings, state.prefs.underline_links)
            != (prefs.focus_rings, prefs.underline_links);
        cx.global_mut::<State>().prefs = prefs;
        apply(cx);
        if drawn {
            // Rings and underlines are read while drawing: every window, cached views too.
            cx.refresh_windows();
        }
    }
}

/// Hands the settings in effect to GPUI and the theme; each redraws only if its value changed.
fn apply(cx: &mut App) {
    let prefs = prefs(cx);
    cx.set_reduce_motion(prefs.reduces_motion());
    theme::set_increase_contrast(prefs.os.increase_contrast, cx);
    theme::set_text_scale(prefs.text_scale(), cx);
}

/// Records the OS settings (read at start, whenever a window becomes active, and when the OS
/// text size changes) and applies them.
pub fn set_os_prefs(os: OsPrefs, cx: &mut App) {
    update(cx, |p| p.os = os);
}

/// The person's own "Reduce motion": on if either it or the OS setting is.
pub fn set_reduce_motion(on: bool, cx: &mut App) {
    update(cx, |p| p.reduce_motion = on);
}

/// The person's own "Always show focus rings".
pub fn set_focus_rings(on: bool, cx: &mut App) {
    update(cx, |p| p.focus_rings = on);
}

/// The person's own "Underline links".
pub fn set_underline_links(on: bool, cx: &mut App) {
    update(cx, |p| p.underline_links = on);
}

/// Sets the person's text size (clamped, and rounded to a whole percent so steps land on
/// 100 % exactly); `None` follows the OS size again.
pub fn set_text_scale(scale: Option<f32>, cx: &mut App) {
    let scale = scale.map(|s| (clamp_text_scale(s) * 100.0).round() / 100.0);
    update(cx, |p| p.text_scale_override = scale);
}

/// One step bigger (`+1`) or smaller (`-1`).
pub fn step_text_scale(steps: i8, cx: &mut App) {
    let current = prefs(cx).text_scale();
    set_text_scale(Some(f32::from(steps).mul_add(TEXT_SCALE_STEP, current)), cx);
}

/// Registers how this platform reads its settings, and reads them now.
pub fn set_prefs_source(source: PrefsSource, cx: &mut App) {
    if cx.has_global::<State>() {
        cx.global_mut::<State>().source = Some(source);
    }
    refresh_os_prefs(cx);
}

/// Reads the OS settings again: through the registered source, or (with none) only GPUI's
/// text size, keeping the rest.
pub fn refresh_os_prefs(cx: &mut App) {
    let Some(state) = cx.try_global::<State>() else {
        return;
    };
    let os = match state.source {
        Some(source) => source(cx),
        None => OsPrefs {
            text_scale: cx.text_scale_factor(),
            ..state.prefs.os
        },
    };
    set_os_prefs(os, cx);
}

/// Call from a window's root view: re-reads the OS settings whenever the window becomes
/// active (the person may have changed them in System Settings meanwhile; §11.1).
pub fn follow<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Subscription {
    cx.observe_window_activation(window, |_, window, cx| {
        if window.is_window_active() {
            refresh_os_prefs(cx);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_scale_is_clamped_and_overrides_the_os() {
        let mut p = Prefs::default();
        assert!((p.text_scale() - 1.0).abs() < f32::EPSILON);
        p.os.text_scale = 2.0;
        assert!((p.text_scale() - 1.3).abs() < f32::EPSILON);
        p.text_scale_override = Some(0.5);
        assert!((p.text_scale() - 0.9).abs() < f32::EPSILON);
        p.text_scale_override = Some(f32::NAN);
        assert!((p.text_scale() - 1.0).abs() < f32::EPSILON);
    }

    /// Settings' "Reduce motion" survives the OS settings being read again (each time a window
    /// becomes active), and the OS's increase contrast reaches the theme.
    #[gpui::test]
    fn your_choices_outlast_os_changes(cx: &mut gpui::TestAppContext) {
        use crate::ActiveTheme as _;
        use crate::tokens::Variant;
        cx.update(|cx| {
            crate::init(crate::theme::Preferences::default(), cx);
            set_reduce_motion(true, cx);
            set_os_prefs(
                OsPrefs {
                    increase_contrast: true,
                    ..OsPrefs::default()
                },
                cx,
            );
            assert!(cx.reduce_motion(), "yours, though the OS has it off");
            assert!(matches!(
                cx.theme().variant(),
                Variant::HighContrastLight | Variant::HighContrastDark
            ));
            set_reduce_motion(false, cx);
            assert!(!cx.reduce_motion());
        });
    }
}
