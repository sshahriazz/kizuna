//! The switches above the main pane: identity, theme, density and text size. Each option is
//! a toggle that sets the kit's appearance through `theme::set_preferences` or
//! `theme::set_text_scale`, so a switch is one redraw, as in the app.

use std::sync::Arc;

use gpui::{
    App, Div, FocusHandle, InteractiveElement as _, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};
use kizuna_ui_kit::prelude::{Clickable as _, Sizable as _, Size, Toggleable as _};
use kizuna_ui_kit::press::Specimen;
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity};
use kizuna_ui_kit::{ActiveTheme as _, Theme};

use crate::chrome::caption;

/// The theme switch: the OS's choice, or one of the four themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
    HighContrastLight,
    HighContrastDark,
}

impl ThemeChoice {
    pub const ALL: [Self; 5] = [
        Self::System,
        Self::Light,
        Self::Dark,
        Self::HighContrastLight,
        Self::HighContrastDark,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::HighContrastLight => "High contrast light",
            Self::HighContrastDark => "High contrast dark",
        }
    }

    /// The mode and contrast this choice stores.
    #[must_use]
    pub const fn preference(self) -> (Mode, Contrast) {
        match self {
            Self::System => (Mode::System, Contrast::System),
            Self::Light => (Mode::Light, Contrast::Standard),
            Self::Dark => (Mode::Dark, Contrast::Standard),
            Self::HighContrastLight => (Mode::Light, Contrast::High),
            Self::HighContrastDark => (Mode::Dark, Contrast::High),
        }
    }

    /// The choice `preferences` hold, if it is one of these (a person may follow the OS for
    /// the mode and not for contrast: then none is on).
    #[must_use]
    pub fn of(preferences: Preferences) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|choice| choice.preference() == (preferences.mode, preferences.contrast))
    }
}

/// The text-size switch: the font-size setting's range (`tokens::TEXT_SCALE`) in steps of
/// 10 %.
pub const TEXT_SIZES: [(f32, &str); 5] = [
    (0.9, "90 %"),
    (1.0, "100 %"),
    (1.1, "110 %"),
    (1.2, "120 %"),
    (1.3, "130 %"),
];

/// How many options the switches have (one focus handle each).
pub const COUNT: usize =
    Identity::ALL.len() + ThemeChoice::ALL.len() + Density::ALL.len() + TEXT_SIZES.len();

/// An option's id (`identity-Washi`), also the tests' selector.
#[must_use]
pub fn id(group: &str, option: &str) -> SharedString {
    format!("{}-{option}", group.to_lowercase()).into()
}

/// The switches, each option a Tab stop through `focus` (in order).
pub fn bar(focus: &[FocusHandle], cx: &App) -> Div {
    let preferences = theme::preferences(cx);
    let scale = theme::text_scale(cx);
    let theme = Arc::clone(cx.theme());
    let mut focus = focus.iter();
    let identity = Identity::ALL.map(|identity| {
        let set = move |cx: &mut App| {
            let preferences = Preferences {
                identity: Some(identity),
                ..theme::preferences(cx)
            };
            theme::set_preferences(preferences, cx);
        };
        (
            identity.name(),
            preferences.shown_identity() == identity,
            set,
        )
    });
    let shown = ThemeChoice::of(preferences);
    let themes = ThemeChoice::ALL.map(|choice| {
        let set = move |cx: &mut App| {
            let (mode, contrast) = choice.preference();
            let preferences = Preferences {
                mode,
                contrast,
                ..theme::preferences(cx)
            };
            theme::set_preferences(preferences, cx);
        };
        (choice.name(), shown == Some(choice), set)
    });
    let densities = Density::ALL.map(|density| {
        let set = move |cx: &mut App| {
            let preferences = Preferences {
                density,
                ..theme::preferences(cx)
            };
            theme::set_preferences(preferences, cx);
        };
        let name = match density {
            Density::Comfortable => "Comfortable",
            Density::Compact => "Compact",
        };
        (name, preferences.density == density, set)
    });
    let sizes = TEXT_SIZES.map(|(size, name)| {
        let set = move |cx: &mut App| theme::set_text_scale(size, cx);
        (name, (scale - size).abs() < f32::EPSILON * 8., set)
    });
    div()
        .flex()
        .flex_wrap()
        .items_end()
        .gap(theme.space.s6)
        .px(theme.space.s6)
        .py(theme.space.s3)
        .border_b(theme.line.divider)
        .border_color(theme.colors.border_subtle)
        .child(group("Identity", identity, &mut focus, &theme))
        .child(group("Theme", themes, &mut focus, &theme))
        .child(group("Density", densities, &mut focus, &theme))
        .child(group("Text size", sizes, &mut focus, &theme))
}

/// One switch: a caption over its options, the one in effect on.
fn group<'a, F: Fn(&mut App) + 'static>(
    name: &'static str,
    options: impl IntoIterator<Item = (&'static str, bool, F)>,
    focus: &mut impl Iterator<Item = &'a FocusHandle>,
    theme: &Theme,
) -> impl gpui::IntoElement {
    let options = options.into_iter().map(|(option, on, set)| {
        let plate = Specimen::new(id(name, option), option)
            .size(Size::Small)
            .toggle_state(on)
            .on_click(move |_, _, cx| set(cx));
        match focus.next() {
            Some(handle) => plate.focusable(handle),
            None => plate,
        }
    });
    div()
        .id(SharedString::from(format!("switch-{name}")))
        .role(Role::Group)
        .aria_label(name)
        .flex()
        .flex_col()
        .gap(theme.space.s1_5)
        .child(caption(name, theme))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(theme.space.s1)
                .children(options),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_sizes_span_the_settings_range() {
        let [min, max] = kizuna_ui_kit::tokens::TEXT_SCALE;
        assert_eq!(TEXT_SIZES.first().map(|(s, _)| *s), Some(min));
        assert_eq!(TEXT_SIZES.last().map(|(s, _)| *s), Some(max));
    }

    #[test]
    fn each_theme_choice_reads_back_from_what_it_stores() {
        for choice in ThemeChoice::ALL {
            let (mode, contrast) = choice.preference();
            let preferences = Preferences {
                mode,
                contrast,
                ..Preferences::default()
            };
            assert_eq!(ThemeChoice::of(preferences), Some(choice));
        }
        let mixed = Preferences {
            mode: Mode::System,
            contrast: Contrast::High,
            ..Preferences::default()
        };
        assert_eq!(ThemeChoice::of(mixed), None);
    }
}
