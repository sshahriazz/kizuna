//! Forms (slice 1.10): a visible label over each field, a hint under it, and
//! a checklist of rules that tick as people type (a new PIN's rules).
//!
//! The visible label repeats the field's accessible name (set when the
//! [`crate::TextEditor`] is made), so screen readers read it once, on the
//! field.

use gpui::{
    Div, ElementId, InteractiveElement, IntoElement, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::icon::{self, Icon};
use crate::tokens::space;
use crate::{Theme, TypographyExt, a11y, typography};

/// `label` in Small strong over `input`.
pub fn field(label: impl Into<SharedString>, input: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(space::S1_5))
        .child(
            div()
                .type_style(&typography::SMALL)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.colors.text_secondary)
                .child(label.into()),
        )
        .child(input)
}

/// A line of help under a field or form, in `text.muted`.
pub fn hint(id: impl Into<ElementId>, text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&typography::SMALL)
        .text_color(theme.colors.text_muted)
        .child(a11y::text(id, text))
}

/// Rules a value must meet, each ticked when met: a list named `label`
/// whose items read "6 to 8 digits: met" / "…: not met".
pub fn rules(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    items: &[(&'static str, bool)],
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    let id: ElementId = id.into();
    div()
        .id(id.clone())
        .role(Role::List)
        .aria_label(label)
        .flex()
        .flex_col()
        .gap(px(space::S1))
        .children(items.iter().enumerate().map(|(i, &(rule, met))| {
            div()
                .id(ElementId::NamedInteger(
                    format!("{id}-rule").into(),
                    i as u64,
                ))
                .role(Role::ListItem)
                .aria_label(format!("{rule}: {}", if met { "met" } else { "not met" }))
                .aria_position_in_set(i + 1)
                .aria_size_of_set(items.len())
                .flex()
                .items_center()
                .gap(px(space::S1_5))
                .type_style(&typography::SMALL)
                .text_color(if met {
                    c.success_text
                } else {
                    c.text_secondary
                })
                .child(icon::icon(
                    if met { Icon::CircleCheck } else { Icon::Minus },
                    if met { c.success } else { c.text_muted },
                ))
                .child(rule)
        }))
}
