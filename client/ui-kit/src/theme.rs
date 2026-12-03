//! Themes (§1.7, §13): light, dark and high contrast; follows the OS by default.

use gpui::{App, BoxShadow, Context, Global, Subscription, Window, WindowAppearance, point, px};

use crate::tokens::{Colors, Elevation, Variant, shadow_token};

/// What the person chose in Settings → Appearance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ThemePreference {
    /// Light or dark, following the OS appearance (live).
    #[default]
    System,
    Light,
    Dark,
    HighContrast,
}

impl ThemePreference {
    pub const ALL: [Self; 4] = [Self::System, Self::Light, Self::Dark, Self::HighContrast];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "Follow system",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::HighContrast => "High contrast",
        }
    }

    /// The variant shown for this preference under the OS `appearance`.
    #[must_use]
    pub fn resolve(self, appearance: WindowAppearance) -> Variant {
        self.resolve_with(appearance, false)
    }

    /// As [`resolve`](Self::resolve), also honouring the OS "Increase contrast"
    /// setting: following the system then means High contrast. An explicit
    /// choice always wins.
    #[must_use]
    pub fn resolve_with(self, appearance: WindowAppearance, increase_contrast: bool) -> Variant {
        match self {
            Self::System if increase_contrast => Variant::HighContrast,
            Self::System => match appearance {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => Variant::Dark,
                WindowAppearance::Light | WindowAppearance::VibrantLight => Variant::Light,
            },
            Self::Light => Variant::Light,
            Self::Dark => Variant::Dark,
            Self::HighContrast => Variant::HighContrast,
        }
    }
}

/// The active theme: semantic colours and shadows of one variant.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub variant: Variant,
    pub colors: Colors,
}

impl Theme {
    #[must_use]
    pub fn new(variant: Variant) -> Self {
        Self {
            variant,
            colors: Colors::of(variant),
        }
    }

    /// GPUI shadows for `elevation` in this theme.
    #[must_use]
    pub fn shadow(&self, elevation: Elevation) -> Vec<BoxShadow> {
        shadow_token(elevation)
            .layers(self.variant)
            .iter()
            .map(|l| BoxShadow {
                color: gpui::Rgba {
                    r: ((l.rgb >> 16) & 0xff) as f32 / 255.0,
                    g: ((l.rgb >> 8) & 0xff) as f32 / 255.0,
                    b: (l.rgb & 0xff) as f32 / 255.0,
                    a: l.alpha,
                }
                .into(),
                offset: point(px(l.x), px(l.y)),
                blur_radius: px(l.blur),
                spread_radius: px(l.spread),
                inset: l.inset,
            })
            .collect()
    }
}

struct ThemeState {
    preference: ThemePreference,
    appearance: WindowAppearance,
    increase_contrast: bool,
    theme: Theme,
}

impl Global for ThemeState {}

impl ThemeState {
    fn update(&mut self) {
        let variant = self
            .preference
            .resolve_with(self.appearance, self.increase_contrast);
        if variant != self.theme.variant {
            self.theme = Theme::new(variant);
        }
    }
}

/// `cx.theme()` from any view or app context.
pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        &self.global::<ThemeState>().theme
    }
}

/// Installs the theme (following the OS) and registers the bundled fonts.
pub fn init(cx: &mut App) {
    if let Err(err) = crate::fonts::register(cx) {
        log::error!("{err:#}");
    }
    let appearance = cx.window_appearance();
    let preference = ThemePreference::default();
    cx.set_global(ThemeState {
        preference,
        appearance,
        increase_contrast: false,
        theme: Theme::new(preference.resolve(appearance)),
    });
    crate::a11y::init(cx);
}

#[must_use]
pub fn preference(cx: &App) -> ThemePreference {
    cx.global::<ThemeState>().preference
}

/// Changes the preference and redraws every window.
pub fn set_preference(preference: ThemePreference, cx: &mut App) {
    let state = cx.global_mut::<ThemeState>();
    state.preference = preference;
    state.update();
    cx.refresh_windows();
}

/// Records a new OS appearance (light/dark) and redraws if the theme changed.
pub fn set_system_appearance(appearance: WindowAppearance, cx: &mut App) {
    let state = cx.global_mut::<ThemeState>();
    if state.appearance != appearance {
        state.appearance = appearance;
        state.update();
        cx.refresh_windows();
    }
}

/// Records the OS "Increase contrast" setting (see [`crate::a11y::set_os_prefs`]).
pub fn set_increase_contrast(on: bool, cx: &mut App) {
    let state = cx.global_mut::<ThemeState>();
    if state.increase_contrast != on {
        state.increase_contrast = on;
        state.update();
        cx.refresh_windows();
    }
}

/// Call from a window's root view: keeps the theme in step with the OS appearance.
pub fn follow_system_appearance<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    set_system_appearance(window.appearance(), cx);
    cx.observe_window_appearance(window, |_, window, cx| {
        set_system_appearance(window.appearance(), cx);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_follows_the_os_and_explicit_choices_win() {
        use WindowAppearance::{Dark, Light, VibrantDark};
        assert_eq!(ThemePreference::System.resolve(Light), Variant::Light);
        assert_eq!(ThemePreference::System.resolve(VibrantDark), Variant::Dark);
        assert_eq!(ThemePreference::Light.resolve(Dark), Variant::Light);
        assert_eq!(
            ThemePreference::HighContrast.resolve(Light),
            Variant::HighContrast
        );
    }

    #[test]
    fn increase_contrast_turns_follow_system_into_high_contrast() {
        use WindowAppearance::{Dark, Light};
        let hc = Variant::HighContrast;
        assert_eq!(ThemePreference::System.resolve_with(Light, true), hc);
        assert_eq!(ThemePreference::System.resolve_with(Dark, true), hc);
        // An explicit choice still wins.
        assert_eq!(
            ThemePreference::Dark.resolve_with(Light, true),
            Variant::Dark
        );
    }

    #[test]
    fn shadows_convert_every_layer() {
        let dark = Theme::new(Variant::Dark);
        let modal = dark.shadow(Elevation::Modal);
        assert_eq!(modal.len(), 3, "two drops plus the rim light");
        assert!(modal[2].inset && modal[2].offset.y == px(1.0));
        assert!(
            Theme::new(Variant::Light)
                .shadow(Elevation::Base)
                .is_empty()
        );
    }

    #[gpui::test]
    fn the_theme_follows_preference_and_appearance(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            init(cx);
            set_system_appearance(WindowAppearance::Dark, cx);
            assert_eq!(cx.theme().variant, Variant::Dark);
            set_preference(ThemePreference::HighContrast, cx);
            assert_eq!(cx.theme().variant, Variant::HighContrast);
            set_preference(ThemePreference::System, cx);
            set_system_appearance(WindowAppearance::Light, cx);
            assert_eq!(cx.theme().variant, Variant::Light);
            assert_eq!(cx.theme().colors, Colors::of(Variant::Light));
        });
    }
}
