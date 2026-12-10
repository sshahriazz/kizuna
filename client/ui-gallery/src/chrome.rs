//! The Gallery's own titles, sections and text, built from the kit's headings and text roles
//! (K11), so the Gallery reads as any screen does: a page title at level 1 and its sections'
//! headings at level 2.

use gpui::{Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};
use kizuna_ui_kit::heading::{Heading, page_title, section_heading};
use kizuna_ui_kit::text::{self, Text};
use kizuna_ui_kit::{Theme, TypographyExt as _};

/// A page's title and the line under it.
pub fn page_header(title: &'static str, about: impl Into<SharedString>, _: &Theme) -> Heading {
    page_title(title, title).intro(about)
}

/// A titled section of a page: its heading, then what the caller adds.
pub fn section(title: &'static str, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s3)
        .child(section_heading(title, title))
}

/// Secondary text: what a section or entry is about.
pub fn muted(content: impl Into<SharedString>, _: &Theme) -> Text {
    text::secondary(content)
}

/// A token's name, or a small label.
pub fn caption(content: impl Into<SharedString>, _: &Theme) -> Text {
    text::caption(content)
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
