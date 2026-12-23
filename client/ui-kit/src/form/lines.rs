//! The lines under a control (docs/04 §9.3 *Form field*): the hint and the error line.
//!
//! - The **hint**: `small`, `text-muted`. Under a text field it is already the field's
//!   description, so it is plain text here (heard once, on the field); under a control the
//!   kit can't describe (a switch, a select) it is read on its own, as a `Label`.
//! - The **error line**: `alert-circle` at `size-icon-sm` and `small` text, both `danger-text`,
//!   `space-1-5` apart. It is an `Alert`, so screen readers announce it when it appears
//!   (assertively, §10.3), and a text field also hears it as its description. It never
//!   truncates; a long one wraps, the icon on its first line.

use gpui::{
    AnyElement, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div,
};

use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::{Theme, TypographyExt as _};

/// The hint `text`; `readable` makes it a `Label` with element `id`, for a control whose
/// description the kit can't set.
pub(crate) fn hint(
    id: impl Into<ElementId>,
    text: SharedString,
    readable: bool,
    theme: &Theme,
) -> AnyElement {
    let line = div()
        .type_style(&theme.text.small)
        .text_color(theme.colors.text_muted);
    if readable {
        line.id(id.into())
            .role(Role::Label)
            .aria_label(text.clone())
            .child(text)
            .into_any_element()
    } else {
        line.child(text).into_any_element()
    }
}

/// The error line saying `text`, an `Alert` with element `id`.
pub(crate) fn error_line(
    id: impl Into<ElementId>,
    text: SharedString,
    theme: &Theme,
) -> Stateful<Div> {
    let small = &theme.text.small;
    // The icon sits on the first line's centre, however many lines the message takes.
    let glyph = div()
        .flex_none()
        .flex()
        .items_center()
        .h(small.line_height)
        .child(
            icon(Icon::AlertCircle)
                .icon_size(IconSize::Sm)
                .color(IconColor::Danger),
        );
    div()
        .id(id.into())
        .role(Role::Alert)
        .aria_label(text.clone())
        .debug_selector(|| "error-line".to_owned())
        // In a row it may be narrower than its words: they wrap.
        .min_w_0()
        .max_w_full()
        .flex()
        .items_start()
        .gap(theme.space.s1_5)
        .type_style(small)
        .text_color(theme.colors.danger_text)
        .child(glyph)
        .child(div().min_w_0().child(text))
}
