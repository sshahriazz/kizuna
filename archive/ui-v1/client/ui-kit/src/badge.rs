//! Badges (§9 Badges): small labels that say what state something is in.
//! One [`Tone`] for the whole app picks their colour.
//!
//! - [`tag`]: a soft, filled pill ("This device", a forum tag);
//! - [`label`]: a neutral square-cornered label (a role, a file kind);
//! - [`pill`]: an outlined pill for a state that matters ("All stopped",
//!   "Staging");
//! - [`status`]: a dot and a word ("Active", "Banned");
//! - [`dot`]: the dot alone;
//! - [`count`]: a number on a solid pill (unread, waiting).

use gpui::{Div, FontWeight, Hsla, ParentElement, SharedString, Styled, div, px};

use crate::theme::Theme;
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};

/// What a badge says about its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// Nothing to note.
    #[default]
    Neutral,
    /// Ours, chosen, new.
    Accent,
    /// Working, done, allowed.
    Good,
    /// Needs attention soon.
    Warning,
    /// Broken, stopped, denied.
    Danger,
}

impl Tone {
    /// The tone's text colour (≥ 4.5:1 on the app surfaces).
    #[must_use]
    pub fn text(self, theme: &Theme) -> Hsla {
        let c = theme.colors;
        match self {
            Self::Neutral => c.text_secondary,
            Self::Accent => c.accent_text,
            Self::Good => c.success_text,
            Self::Warning => c.warning_text,
            Self::Danger => c.danger_text,
        }
    }

    /// The tone's solid colour (dots, rules, icons).
    #[must_use]
    pub fn solid(self, theme: &Theme) -> Hsla {
        let c = theme.colors;
        match self {
            Self::Neutral => c.presence_offline,
            Self::Accent => c.accent_solid,
            Self::Good => c.success,
            Self::Warning => c.warning,
            Self::Danger => c.danger,
        }
    }

    /// A tint of the tone for fills (`bg-control` when neutral).
    #[must_use]
    pub fn tint(self, theme: &Theme) -> Hsla {
        match self {
            Self::Neutral => theme.colors.bg_control,
            _ => self.solid(theme).opacity(0.14),
        }
    }
}

/// A soft, filled pill: `type-caption` in the tone on its tint.
pub fn tag(text: impl Into<SharedString>, tone: Tone, theme: &Theme) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(space::S1))
        .px(px(space::S2))
        .h(px(20.0))
        .rounded_full()
        .bg(tone.tint(theme))
        .type_style(&typography::CAPTION)
        .font_weight(FontWeight::MEDIUM)
        .text_color(tone.text(theme))
        .child(text.into())
}

/// A neutral, square-cornered label: `type-caption` on `bg-control`.
pub fn label(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(space::S1))
        .px(px(space::S1_5))
        .py(px(space::S0_5))
        .rounded(px(radius::SM))
        .bg(theme.colors.bg_control)
        .type_style(&typography::CAPTION)
        .text_color(theme.colors.text_secondary)
        .child(text.into())
}

/// An outlined pill in the tone: a state that matters.
pub fn pill(text: impl Into<SharedString>, tone: Tone, theme: &Theme) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(space::S1))
        .px(px(space::S2))
        .h(px(20.0))
        .rounded_full()
        .border_1()
        .border_color(tone.solid(theme))
        .type_style(&typography::CAPTION)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tone.text(theme))
        .child(text.into())
}

/// A dot of `color`, `size` across.
pub fn dot(color: Hsla, size: f32) -> Div {
    div().flex_none().size(px(size)).rounded_full().bg(color)
}

/// A 6-px dot in the tone, then `text` in the tone.
pub fn status(text: impl Into<SharedString>, tone: Tone, theme: &Theme) -> Div {
    // It may shrink: a long status wraps inside its card, the dot stays.
    div()
        .min_w_0()
        .flex()
        .items_start()
        .gap(px(space::S1))
        .type_style(&typography::CAPTION)
        .font_weight(FontWeight::MEDIUM)
        .text_color(match tone {
            Tone::Neutral => theme.colors.text_muted,
            _ => tone.text(theme),
        })
        // Centred on the first line (caption: 16-px lines).
        .child(dot(tone.solid(theme), 6.0).mt(px(5.0)))
        .child(div().min_w_0().child(text.into()))
}

/// `count` (99+ past 99) on a solid pill: danger for unread mentions,
/// accent for things waiting on you.
pub fn count(count: usize, tone: Tone, theme: &Theme) -> Div {
    let c = theme.colors;
    let (fill, fg) = match tone {
        Tone::Danger => (c.danger_solid, c.text_on_danger),
        Tone::Accent | Tone::Good | Tone::Warning => (c.accent_solid, c.text_on_accent),
        Tone::Neutral => (c.bg_pressed, c.text_primary),
    };
    let text = if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    };
    div()
        .flex_none()
        .min_w(px(18.0))
        .h(px(18.0))
        .px(px(space::S1))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(fill)
        .type_style(&typography::MICRO)
        .text_color(fg)
        .child(text)
}
