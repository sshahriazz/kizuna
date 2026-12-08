//! Text roles (§6 Type): what a run of text *is*, so features never pick a
//! size and a colour by hand. Each is a `div` with the type style and
//! colour set; style or nest it as any element.
//!
//! - [`caption`]: the smallest supporting text (timestamps, counts);
//! - [`muted`]: help and secondary detail;
//! - [`secondary`]: detail that still carries meaning (a last message);
//! - [`strong`]: a title in a row or card;
//! - [`mono`]: codes, ids, keys (`kz-Q4mR`);
//! - [`meta`]: parts joined with " · " ("Mac · Lisbon · now");
//! - [`two_lines`]: a title over a line of detail;
//! - [`quote`]: quoted text, behind a rule;
//! - [`code_block`]: preformatted code;
//! - [`keycap`]: a key ("⌘K");
//! - [`name`]: a row's name, standing out when unread ([`Emphasis`]);
//! - [`toned`]: a caption in a tone (queued, failed, over a limit);
//! - [`readable`] / [`spoken`]: any of these as a screen reader `Label`.

use gpui::{
    Div, ElementId, ParentElement, Role, SharedString, Stateful, Styled, div, prelude::*, px,
};

use crate::theme::Theme;
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};

/// `type-caption` in `text-muted`.
pub fn caption(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&typography::CAPTION)
        .text_color(theme.colors.text_muted)
        .child(text.into())
}

/// `type-small` in `text-muted`.
pub fn muted(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&typography::SMALL)
        .text_color(theme.colors.text_muted)
        .child(text.into())
}

/// `type-small` in `text-secondary`.
pub fn secondary(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&typography::SMALL)
        .text_color(theme.colors.text_secondary)
        .child(text.into())
}

/// `type-body-strong` in `text-primary`.
pub fn strong(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&typography::BODY_STRONG)
        .text_color(theme.colors.text_primary)
        .child(text.into())
}

/// `type-code` in `text-primary`.
pub fn mono(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&typography::CODE)
        .text_color(theme.colors.text_primary)
        .child(text.into())
}

/// The non-empty `parts` joined with " · ", as [`muted`] text that
/// truncates.
pub fn meta<S: Into<SharedString>>(parts: impl IntoIterator<Item = S>, theme: &Theme) -> Div {
    let line = parts
        .into_iter()
        .map(Into::into)
        .filter(|p: &SharedString| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    muted(line, theme).min_w_0().truncate()
}

/// A [`strong`] title over a [`secondary`] line; both truncate.
pub fn two_lines(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(strong(title, theme).truncate())
        .child(secondary(detail, theme).truncate())
}

/// Quoted text: `type-small` on `bg-sunken` behind a 2-px rule.
pub fn quote(text: impl Into<SharedString>, theme: &Theme) -> Div {
    let c = theme.colors;
    div()
        .px(px(space::S3))
        .py(px(space::S2))
        .rounded(px(radius::MD))
        .bg(c.bg_sunken)
        .border_l_2()
        .border_color(c.border_strong)
        .type_style(&typography::SMALL)
        .text_color(c.text_secondary)
        .child(text.into())
}

/// Preformatted `code`, one line per line, on `bg-sunken`.
pub fn code_block(id: impl Into<ElementId>, code: &str, theme: &Theme) -> Stateful<Div> {
    let c = theme.colors;
    div()
        .id(id)
        .role(Role::Code)
        .aria_label(SharedString::from(code.to_owned()))
        .p(px(space::S3))
        .rounded(px(radius::MD))
        .bg(c.bg_sunken)
        .border_1()
        .border_color(c.border_subtle)
        .type_style(&typography::CODE)
        .text_color(c.text_primary)
        .flex()
        .flex_col()
        .children(
            code.lines()
                .map(|l| div().child(SharedString::from(l.to_owned()))),
        )
}

/// A key or chord, as on the keyboard.
pub fn keycap(text: impl Into<SharedString>, theme: &Theme) -> Div {
    let c = theme.colors;
    div()
        .flex_none()
        .px(px(space::S1_5))
        .py(px(space::S0_5))
        .min_w(px(24.0))
        .flex()
        .justify_center()
        .rounded(px(radius::SM))
        .border_1()
        .border_color(c.border_strong)
        .bg(c.bg_sunken)
        .type_style(&typography::SMALL)
        .text_color(c.text_secondary)
        .child(text.into())
}

/// A run of `text` in `role` (any of the roles above) that screen readers
/// read on its own: a `Label` with `id`, named by the text (a status line
/// in a card, a fact in a profile).
pub fn readable(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    role: fn(SharedString, &Theme) -> Div,
    theme: &Theme,
) -> Stateful<Div> {
    let text = text.into();
    spoken(role(text.clone(), theme), id, text)
}

/// `run` (a text role) as a screen reader `Label` with `id`, named
/// `words` when what is heard differs from what is shown.
pub fn spoken(run: Div, id: impl Into<ElementId>, words: impl Into<SharedString>) -> Stateful<Div> {
    run.id(id).role(Role::Label).aria_label(words)
}

/// How a row's name stands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Emphasis {
    /// As the row draws it.
    #[default]
    Normal,
    /// Something new in it (an unread DM or channel): semibold, `text-primary`.
    Unread,
    /// Quiet (muted, offline, read and old): `text-muted`.
    Dimmed,
}

/// The name in a row (a channel, a DM, a person, a result): the row's own
/// size and colour unless `emphasis` changes them; it takes the room left
/// and truncates.
pub fn name(text: impl Into<SharedString>, emphasis: Emphasis, theme: &Theme) -> Div {
    let c = theme.colors;
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .map(|d| match emphasis {
            Emphasis::Normal => d,
            Emphasis::Unread => d
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(c.text_primary),
            Emphasis::Dimmed => d.text_color(c.text_muted),
        })
        .child(text.into())
}

/// `type-caption` in `tone`'s text colour (queued, failed, over a limit),
/// with an icon before it when given. Not announced: pair it with a live
/// region when it changes on its own.
pub fn toned(
    text: impl Into<SharedString>,
    tone: crate::badge::Tone,
    icon: Option<crate::icon::Icon>,
    theme: &Theme,
) -> Div {
    let color = tone.text(theme);
    div()
        .flex()
        .items_center()
        .gap(px(space::S1))
        .type_style(&typography::CAPTION)
        .text_color(color)
        .children(icon.map(|i| crate::icon::icon(i, color).size(px(12.0))))
        .child(text.into())
}
