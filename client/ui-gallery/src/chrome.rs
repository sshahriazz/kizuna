//! The Gallery's own text and sections, from the theme's tokens. The kit's text and heading
//! components (K11) replace these when they land.

use gpui::{Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};
use kizuna_ui_kit::{Theme, TypographyExt as _};

/// A page's heading and the line under it.
pub fn page_header(title: &'static str, about: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s1)
        .child(
            div()
                .type_style(&theme.text.title)
                .text_color(theme.colors.text_primary)
                .child(title),
        )
        .child(muted(about, theme))
}

/// A titled section of a page.
pub fn section(title: &'static str, theme: &Theme) -> Div {
    div().flex().flex_col().gap(theme.space.s3).child(
        div()
            .type_style(&theme.text.heading)
            .text_color(theme.colors.text_primary)
            .child(title),
    )
}

/// Secondary text: what a section or entry is about.
pub fn muted(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&theme.text.body)
        .text_color(theme.colors.text_secondary)
        .child(text.into())
}

/// A token's name, or a small label.
pub fn caption(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&theme.text.caption)
        .text_color(theme.colors.text_muted)
        .child(text.into())
}

/// Items that wrap onto as many lines as the pane needs.
pub fn wrap(theme: &Theme) -> Div {
    div().flex().flex_wrap().gap(theme.space.s4)
}

/// A labelled sample: the sample, then its name and value under it.
pub fn labelled(
    sample: impl IntoElement,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s1_5)
        .w(theme.size.label_column)
        .child(sample)
        .child(
            div()
                .type_style(&theme.text.label)
                .text_color(theme.colors.text_primary)
                .child(name.into()),
        )
        .child(caption(value, theme))
}

/// A length as the tokens write it (`12 px`).
pub fn length(value: gpui::Pixels) -> String {
    format!("{} px", f32::from(value))
}
