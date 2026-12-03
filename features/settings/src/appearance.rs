//! Settings → Appearance: theme, density and text size, applied as you
//! choose.
//!
//! - **Theme** goes to the UI kit (`theme::set_preference`): match the
//!   system, light, dark or high contrast.
//! - **Density** is kept in this crate ([`crate::choices`]): the kit has no
//!   density yet, so the app reads it from there.
//! - **Text size** is the kit's (`a11y::step_text_scale`, 90–130 %, the
//!   same as ⌘= / ⌘− / ⌘0).
//!
//! Keys: the theme and density radio groups (one tab stop each, arrows
//! choose), then Smaller, Bigger and Reset (they stay where they are at
//! the ends of the range, so focus never drops out from under you).

use gpui::{
    Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::choice::radio_group;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, ThemePreference, TypographyExt, a11y, shortcuts, theme, typography,
};

use crate::common::{self, stop};
use crate::{Density, choices, set_choices};

/// The theme choices as this page names them.
fn theme_label(p: ThemePreference) -> &'static str {
    match p {
        ThemePreference::System => "Match system",
        ThemePreference::Light => "Light",
        ThemePreference::Dark => "Dark",
        ThemePreference::HighContrast => "High contrast",
    }
}

pub struct AppearanceSettings {
    themes: RovingList,
    densities: RovingList,
    smaller: FocusHandle,
    bigger: FocusHandle,
    reset: FocusHandle,
}

/// The text size in whole percent.
#[must_use]
pub fn text_percent(cx: &gpui::App) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let p = (a11y::prefs(cx).text_scale() * 100.0).round() as u32;
    p
}

impl AppearanceSettings {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let labels = ThemePreference::ALL
            .iter()
            .map(|p| SharedString::from(theme_label(*p)))
            .collect();
        let densities = Density::ALL
            .iter()
            .map(|d| SharedString::from(d.label()))
            .collect();
        Self {
            themes: RovingList::new(labels, true, cx),
            densities: RovingList::new(densities, true, cx),
            smaller: stop(cx),
            bigger: stop(cx),
            reset: stop(cx),
        }
    }

    fn set_theme(ix: usize, cx: &mut gpui::App) {
        if let Some(p) = ThemePreference::ALL.get(ix) {
            theme::set_preference(*p, cx);
        }
    }

    fn set_density(ix: usize, cx: &mut gpui::App) {
        if let Some(d) = Density::ALL.get(ix).copied() {
            set_choices(|c| c.density = d, cx);
        }
    }
}

impl Render for AppearanceSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let pref = theme::preference(cx);
        let pref_ix = ThemePreference::ALL
            .iter()
            .position(|p| *p == pref)
            .unwrap_or(0);
        let density = choices(cx).density;
        let density_ix = Density::ALL.iter().position(|d| *d == density).unwrap_or(0);
        // The radios follow the setting, wherever it was changed.
        if self.themes.focused(window).is_none() {
            self.themes.select(pref_ix);
        }
        if self.densities.focused(window).is_none() {
            self.densities.select(density_ix);
        }
        let theme_labels: Vec<SharedString> = self.themes.labels().to_vec();
        let themes = focus::roving(
            radio_group(
                "theme",
                "Theme",
                &theme_labels,
                pref_ix,
                &self.themes,
                |ix, _, cx| Self::set_theme(ix, cx),
                &theme,
            ),
            Axis::Both,
            |v: &mut Self| &mut v.themes,
            |_, ix, _, cx| Self::set_theme(ix, cx),
            cx,
        );
        let density_labels: Vec<SharedString> = self.densities.labels().to_vec();
        let densities = focus::roving(
            radio_group(
                "density",
                "Density",
                &density_labels,
                density_ix,
                &self.densities,
                |ix, _, cx| Self::set_density(ix, cx),
                &theme,
            ),
            Axis::Both,
            |v: &mut Self| &mut v.densities,
            |_, ix, _, cx| Self::set_density(ix, cx),
            cx,
        );
        let percent = text_percent(cx);
        let scale = a11y::prefs(cx).text_scale();
        let keys = |id: &str, cx: &gpui::App| shortcuts::display(cx, id).unwrap_or_default();
        let hint = format!(
            "{} and {} change it anywhere; {} goes back to your system's size.",
            keys("kit.text-bigger", cx),
            keys("kit.text-smaller", cx),
            keys("kit.text-reset", cx),
        );
        let size = div()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .child(
                icon_button(
                    "text-smaller",
                    Icon::Minus,
                    "Smaller text",
                    &self.smaller,
                    &theme,
                )
                .when(scale <= a11y::TEXT_SCALE_MIN + 0.001, |b| {
                    b.aria_description("Already the smallest")
                })
                .on_click(|_, _, cx| a11y::step_text_scale(-1, cx)),
            )
            .child(
                div()
                    .id("text-size")
                    .debug_selector(|| "text-size".into())
                    .role(Role::Status)
                    .aria_label(format!("Text size {percent} %"))
                    .min_w(px(64.0))
                    .h(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::MD))
                    .bg(c.bg_sunken)
                    .type_style(&typography::BODY_STRONG)
                    .child(format!("{percent} %")),
            )
            .child(
                icon_button(
                    "text-bigger",
                    Icon::Plus,
                    "Bigger text",
                    &self.bigger,
                    &theme,
                )
                .when(scale >= a11y::TEXT_SCALE_MAX - 0.001, |b| {
                    b.aria_description("Already the biggest")
                })
                .on_click(|_, _, cx| a11y::step_text_scale(1, cx)),
            )
            .child(
                button(
                    "text-reset",
                    "Reset",
                    ButtonStyle::Ghost,
                    &self.reset,
                    &theme,
                )
                .on_click(|_, _, cx| a11y::set_text_scale(None, cx)),
            );
        screen::frame("settings.appearance", "appearance settings", cx)
            .h_auto()
            .child(
                common::body()
                    .child(
                        common::group(
                            "appearance-theme",
                            "Theme",
                            Some("Match system follows your computer's light or dark mode."),
                            &theme,
                        )
                        .child(themes),
                    )
                    .child(
                        common::group(
                            "appearance-density",
                            "Density",
                            Some("Compact fits more messages on screen, with smaller avatars."),
                            &theme,
                        )
                        .child(densities),
                    )
                    .child(
                        common::group("appearance-size", "Text size", None, &theme)
                            .child(size)
                            .child(
                                div()
                                    .type_style(&typography::SMALL)
                                    .text_color(c.text_muted)
                                    .child(a11y::text("text-size-hint", hint)),
                            ),
                    ),
            )
    }
}
