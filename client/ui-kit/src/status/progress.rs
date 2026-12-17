//! The progress bar (docs/04 §9.8 *Progress bar*): determinate only (an unknown length is a
//! [`super::Spinner`]). Its track is `size-progress` tall, `radius-full`, in `bg-control`; its
//! fill `accent-solid`, `radius-full`, or `danger-text` when it failed (§9.8 says
//! `danger-solid`, but on the track that misses 3:1 in dark themes: contrast decides), and
//! `accent-text` on a `bg-sunken` ground ([`ProgressBar::sunken`]: the upload tile), where
//! `accent-solid` on the track falls to 2.86:1 in one identity's light theme; an
//! optional value after it in `caption` `text-muted`, tabular ("45 %"). The fill follows each
//! new value on `spring-snug` and retargets on the next (§7.3 row 46); under reduce motion it
//! jumps.
//!
//! Screen readers hear a progress indicator named by its label, its value a percentage: the
//! number 0–100 and the words ("45%").

use std::sync::Arc;

use gpui::{
    App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, relative,
};

use super::child_id;
use crate::motion::Spring;
use crate::motion::choreography::{self, Sprung};
use crate::tokens::ColorSet;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A progress bar. Build it with [`progress_bar`].
#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    label: SharedString,
    value: f32,
    failed: bool,
    sunken: bool,
    show_value: bool,
}

/// A progress bar named `label` ("Uploading design.fig") at `value`, 0–1, with element `id`.
#[must_use]
pub fn progress_bar(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: f32,
) -> ProgressBar {
    ProgressBar {
        id: id.into(),
        label: label.into(),
        value,
        failed: false,
        sunken: false,
        show_value: false,
    }
}

impl ProgressBar {
    /// What it stood for failed: the fill turns `danger-text` where it stopped.
    #[must_use]
    pub const fn failed(mut self, failed: bool) -> Self {
        self.failed = failed;
        self
    }

    /// Set on `bg-sunken`: the fill is `accent-text`, which keeps 3:1 on the track there in
    /// every theme (a failed fill stays `danger-text`).
    #[must_use]
    pub const fn sunken(mut self, sunken: bool) -> Self {
        self.sunken = sunken;
        self
    }

    /// Shows its value after the track ("45 %").
    #[must_use]
    pub const fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }
}

/// `value` as a whole percentage, 0–100 (a value that isn't a number is 0).
fn percent(value: f32) -> f32 {
    if value.is_nan() {
        return 0.0;
    }
    (value.clamp(0.0, 1.0) * 100.0).round()
}

/// The fill's colour: `danger-text` failed, else `accent-text` on a sunken ground, else
/// `accent-solid` (docs/04 §10.3, *Progress bar: contrast decides*).
fn fill(failed: bool, sunken: bool, c: &ColorSet<Hsla>) -> Hsla {
    if failed {
        c.danger_text
    } else if sunken {
        c.accent_text
    } else {
        c.accent_solid
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let whole = percent(self.value);
        let fill_id = child_id(&self.id, "fill");
        let spring = window
            .use_keyed_state(fill_id.clone(), cx, |_, _| Spring::new())
            .read(cx)
            .clone();
        let mut policy = choreography::sprung(&theme.motion, Sprung::Progress);
        // The spring runs on the share filled; its tolerance is in pixels of a field's width.
        policy.epsilon /= theme.size.field_max.as_f32();
        let shown: f32 = spring.sample(whole / 100.0, &policy, window, cx);
        let fill_colour = fill(self.failed, self.sunken, c);
        let selector = fill_id.to_string();
        let fill = div()
            .debug_selector(move || selector)
            .h_full()
            .w(relative(shown.clamp(0.0, 1.0)))
            .rounded(theme.radius.full)
            .bg(fill_colour);
        let track = div()
            .flex_1()
            .min_w_0()
            .h(theme.size.progress)
            .rounded(theme.radius.full)
            .bg(c.bg_control)
            .child(fill);
        let caption = self.show_value.then(|| {
            div()
                .flex_none()
                .type_style(&theme.text.caption)
                .text_color(c.text_muted)
                .child(format!("{whole}\u{a0}%"))
        });
        let selector = self.id.to_string();
        div()
            .id(self.id)
            .debug_selector(move || selector)
            .role(Role::ProgressIndicator)
            .aria_label(self.label)
            .aria_value(format!("{whole}%"))
            .aria_numeric_value(f64::from(whole))
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(100.0)
            .w_full()
            .flex()
            .items_center()
            .gap(s.s2)
            .child(track)
            .children(caption)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_heard_as_a_whole_percentage() {
        assert_eq!(percent(0.452), 45.0);
        assert_eq!(percent(1.4), 100.0);
        assert_eq!(percent(-0.2), 0.0);
        assert_eq!(percent(f32::NAN), 0.0);
        assert_eq!(format!("{}%", percent(0.45)), "45%");
    }

    #[test]
    fn a_bar_on_a_sunken_ground_fills_with_the_accent_text() {
        use crate::Theme;
        use crate::tokens::{Density, Identity, Variant};
        let theme = Theme::new(Identity::Sumi, Variant::Light, Density::Comfortable, 1.0);
        let c = &theme.colors;
        assert_eq!(fill(false, false, c), c.accent_solid);
        assert_eq!(fill(false, true, c), c.accent_text);
        assert_eq!(fill(true, true, c), c.danger_text);
    }
}
