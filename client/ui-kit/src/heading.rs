//! Headings (§6 Type, §8 Layout): one way to title a page, a section and a
//! group, so every screen reads the same way to sight and to screen
//! readers (each is a `Heading` at its level).
//!
//! - [`page_title`]: a page's title (level 2, `type-title-2`) and an intro;
//! - [`section`]: a titled group of content (level 3, `type-body-strong`),
//!   with an optional line about it;
//! - [`group_label`]: a quiet label over a group of rows (results, members,
//!   navigation), `type-caption` semibold in `text-muted`.
//!
//! - [`title`]: a heading at a level and size the outline decides.
//!
//! The bar at the top of a pane is [`crate::screen::header`].

use gpui::{
    Div, ElementId, FontWeight, ParentElement, Role, SharedString, Stateful, Styled, div,
    prelude::*, px,
};

use crate::theme::Theme;
use crate::tokens::space;
use crate::typography::{self, TypographyExt};

fn child_id(id: &ElementId, part: &str) -> ElementId {
    ElementId::Name(format!("{id}-{part}").into())
}

/// A page's title (`id`-title, level 2) and, when given, one or two
/// sentences about the page (`id`-intro).
pub fn page_title(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    intro: Option<SharedString>,
    theme: &Theme,
) -> Div {
    let id = id.into();
    let title = title.into();
    div()
        .flex()
        .flex_col()
        .gap(px(space::S1))
        .min_w_0()
        .child(
            div()
                .id(child_id(&id, "title"))
                .role(Role::Heading)
                .aria_level(2)
                .aria_label(title.clone())
                .type_style(&typography::TITLE_2)
                .text_color(theme.colors.text_primary)
                .child(title),
        )
        .children(intro.map(|intro| crate::form::hint(child_id(&id, "intro"), intro, theme)))
}

/// A heading at `level` in `style` (a step title at level 1 in
/// `type-title-1`, a person's name at level 2 in `type-title-3`), in
/// `text-primary`. Prefer [`page_title`] and [`section_heading`]; this is
/// for headings whose level the page's outline decides.
pub fn title(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    level: usize,
    style: &'static typography::TypeStyle,
    theme: &Theme,
) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(level)
        .aria_label(text.clone())
        .type_style(style)
        .text_color(theme.colors.text_primary)
        .child(text)
}

/// A section's heading alone (level 3).
pub fn section_heading(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let title = title.into();
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(3)
        .aria_label(title.clone())
        .type_style(&typography::BODY_STRONG)
        .text_color(theme.colors.text_primary)
        .child(title)
}

/// A titled group: a `Group` named `title` holding its heading, a line
/// `about` it (if any), then what is added.
pub fn section(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    about: Option<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let id = id.into();
    let title = title.into();
    div()
        .id(id.clone())
        .role(Role::Group)
        .aria_label(title.clone())
        .flex()
        .flex_col()
        .gap(px(space::S3))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(space::S0_5))
                .child(section_heading(child_id(&id, "heading"), title, theme))
                .children(about.map(|about| {
                    div()
                        .type_style(&typography::SMALL)
                        .text_color(theme.colors.text_secondary)
                        .child(about)
                })),
        )
}

/// A quiet label over a group, a `Heading` at `level`. It has no inset of
/// its own, so it lines up with its column; over list rows use
/// [`crate::list_item::row_heading`], which lines up with the rows' text.
pub fn group_label(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    level: usize,
    theme: &Theme,
) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(level)
        .aria_label(text.clone())
        .pt(px(space::S2))
        .pb(px(space::S1))
        .type_style(&typography::CAPTION)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.colors.text_muted)
        .child(text)
}
