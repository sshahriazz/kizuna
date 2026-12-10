//! Toned panels, or callouts (docs/04 §9.8 *Card, panel and well*): the one block that warns
//! or informs inside content: the kill switch, a legal hold, "Messages here are kept for 30
//! days". A status's `-bg` with its `-border` edge and a `line-tone` bar in its `-solid` down
//! the left, `radius-md`, no shadow, padded `space-3`. Its icon at `size-icon-md` in the
//! status's `-text`, its text in `small` `text-primary`, and optional Small soft buttons.
//! Accent is `accent-subtle`, `accent-border`, an `accent-solid` bar and an `accent-text`
//! icon; neutral is `bg-sunken` with a `border-subtle` edge (as a neutral banner), a
//! `text-muted` bar and a `text-secondary` icon.
//!
//! GPUI draws one edge colour for all four sides and clips to rectangles (§4), so the bar is
//! the panel's own fill showing down its left side: the panel is filled `-solid` with its
//! `-border` edge on the other three sides, and the body inside it is filled `-bg`, its right
//! corners rounded to meet the panel's. Screen readers hear it as a note named by its text.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{action, surface, tone_colour, tone_icon};
use crate::button::Button;
use crate::icon::{Icon, IconSize, icon};
use crate::theme::Tone;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A toned panel. Build it with [`callout`].
#[derive(IntoElement)]
pub struct Callout {
    id: ElementId,
    tone: Tone,
    text: SharedString,
    icon: Option<Icon>,
    actions: Vec<Button>,
}

/// A toned panel in `tone` saying `text`, with element `id`.
#[must_use]
pub fn callout(id: impl Into<ElementId>, tone: Tone, text: impl Into<SharedString>) -> Callout {
    Callout {
        id: id.into(),
        tone,
        text: text.into(),
        icon: None,
        actions: Vec::new(),
    }
}

impl Callout {
    /// Its icon, where the status's own isn't the one.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// One of its actions, drawn as a Small soft button under the text (the panel sets its
    /// style).
    #[must_use]
    pub fn action(mut self, action: Button) -> Self {
        self.actions.push(action);
        self
    }
}

impl RenderOnce for Callout {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (s, small) = (&theme.space, &theme.text.small);
        let tone = self.tone;
        let colours = surface(tone, &theme);
        let (radius, edge) = (theme.radius.md, theme.line.edge);
        let glyph = div()
            .flex_none()
            .flex()
            .items_center()
            .h(small.line_height)
            .child(
                icon(self.icon.unwrap_or(tone_icon(tone)))
                    .icon_size(IconSize::Md)
                    .color(tone_colour(tone)),
            );
        let has_actions = !self.actions.is_empty();
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(s.s2)
            .child(
                div()
                    .type_style(small)
                    .text_color(theme.colors.text_primary)
                    .child(self.text.clone()),
            )
            .when(has_actions, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(s.s2)
                        .children(self.actions.into_iter().map(action::toned)),
                )
            });
        let body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_start()
            .gap(s.s2)
            .p(s.s3)
            .bg(colours.bg)
            .rounded_r(radius - edge)
            .child(glyph)
            .child(words);
        div()
            .id(self.id)
            .role(Role::Note)
            .aria_label(self.text)
            .w_full()
            .flex()
            .rounded(radius)
            .bg(colours.solid)
            .border_color(colours.border)
            .border_t(edge)
            .border_r(edge)
            .border_b(edge)
            .pl(theme.line.tone)
            .child(body)
    }
}
