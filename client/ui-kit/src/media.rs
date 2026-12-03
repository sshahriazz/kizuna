//! Pictures that are not photos (§9): icon tiles, monograms and stacks of
//! avatars, in one set of sizes and shapes.
//!
//! - [`icon_tile`]: an icon on a rounded square in a [`Tone`]'s tint (a
//!   session's device, an integration, a confirmation's subject);
//! - [`monogram`]: letters on a colour (a workspace, an agent);
//! - [`avatar_stack`]: up to `max` people, overlapping.

use gpui::{Div, ElementId, Hsla, ParentElement, SharedString, Styled, div, prelude::*, px};

use crate::avatar::avatar;
use crate::badge::Tone;
use crate::icon::{self, Icon};
use crate::theme::Theme;
use crate::tokens::radius;
use crate::typography::{self, TypographyExt};

/// `icon` centred on a `size` rounded square in `tone`'s tint (`round`: a
/// circle).
pub fn icon_tile(icon: Icon, size: f32, tone: Tone, round: bool, theme: &Theme) -> Div {
    let fg = match tone {
        Tone::Neutral => theme.colors.text_secondary,
        _ => tone.text(theme),
    };
    div()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| {
            if round {
                d.rounded_full()
            } else {
                d.rounded(px(if size >= 40.0 { radius::LG } else { radius::MD }))
            }
        })
        .bg(tone.tint(theme))
        .child(icon::icon(icon, fg).size(px((size * 0.5).round().max(12.0))))
}

/// `text` (one or two letters) on `color`, `size` across.
pub fn monogram(text: impl Into<SharedString>, color: Hsla, size: f32, theme: &Theme) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(if size >= 48.0 { radius::XL } else { radius::LG }))
        .bg(color)
        .type_style(if size >= 48.0 {
            &typography::TITLE_2
        } else {
            &typography::BODY_STRONG
        })
        .text_color(theme.colors.text_on_avatar)
        .child(text.into())
}

/// The first `max` of `people` (user id, name), `size` across, each over
/// the last by a quarter; decorative (name the stack's row instead).
pub fn avatar_stack(
    id: impl Into<ElementId>,
    people: &[(&str, &str)],
    size: f32,
    max: usize,
) -> Div {
    let id: ElementId = id.into();
    div()
        .flex_none()
        .flex()
        .children(
            people
                .iter()
                .take(max)
                .enumerate()
                .map(|(i, &(user, name))| {
                    div()
                        .flex_none()
                        .when(i > 0, |d| d.ml(px(-(size / 4.0).round())))
                        .child(
                            avatar(
                                ElementId::NamedInteger(format!("{id}-avatar").into(), i as u64),
                                user.to_owned(),
                                name.to_owned(),
                                size,
                            )
                            .decorative(),
                        )
                }),
        )
}
