//! The Gallery pages of the form components: text fields and the copy field and form fields
//! (`fields`), the rules checklist, setting rows and field triggers (`rows`).

mod fields;
mod rows;

use gpui::{AnyElement, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use crate::{Theme, TypographyExt as _};

/// `el` under a caption saying what it shows (plain text: not read on its own).
fn captioned(caption: impl Into<SharedString>, el: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s1_5)
        .child(
            div()
                .type_style(&theme.text.caption)
                .text_color(theme.colors.text_muted)
                .child(caption.into()),
        )
        .child(el)
}

/// A page's samples in a column as wide as a settings page.
fn page(items: impl IntoIterator<Item = impl IntoElement>, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s6)
        .w_full()
        .max_w(theme.layout.content_max)
        .children(items)
        .into_any_element()
}
