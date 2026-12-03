//! Buttons (§9): primary, secondary, ghost and danger, 32 px tall, with the
//! keyboard focus glow. Enter or Space clicks the focused button.

use gpui::{
    Div, ElementId, FocusHandle, InteractiveElement, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::theme::Theme;
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};
use crate::{Elevation, FocusGlow};

/// What a button does, which sets how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonStyle {
    /// The one main action (`accent.solid`).
    Primary,
    /// Other actions (`bg.hover` fill).
    #[default]
    Secondary,
    /// Low-emphasis actions (transparent until hovered).
    Ghost,
    /// Irreversible actions only (`danger` fill, white text).
    Danger,
}

/// A labelled button that takes focus through `focus`. Add `on_click`.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    style: ButtonStyle,
    focus: &FocusHandle,
    theme: &Theme,
) -> Stateful<Div> {
    let label = label.into();
    let c = theme.colors;
    let (bg, fg, hover) = match style {
        ButtonStyle::Primary => (c.accent_solid, c.text_on_accent, c.accent_solid_hover),
        ButtonStyle::Secondary => (c.bg_hover, c.text_primary, c.bg_selected),
        ButtonStyle::Ghost => (gpui::transparent_black(), c.text_primary, c.bg_hover),
        ButtonStyle::Danger => (c.danger_solid, c.text_on_danger, c.danger_solid_hover),
    };
    let base = div()
        .id(id)
        .track_focus(focus)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .justify_center()
        .h(px(32.0))
        .px(px(space::S3))
        .rounded(px(radius::MD))
        .type_style(&typography::BODY_STRONG)
        .bg(bg)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .focus_glow_on(
            theme,
            if style == ButtonStyle::Ghost {
                c.bg_hover
            } else {
                bg
            },
        )
        .child(label);
    match style {
        ButtonStyle::Primary => base.shadow(theme.shadow(Elevation::Button)),
        _ => base,
    }
}

/// A square, icon-only button (pair it with a [`crate::overlay::tooltip`]
/// that names it).
pub fn icon_button(
    id: impl Into<ElementId>,
    glyph: impl Into<SharedString>,
    label: impl Into<SharedString>,
    focus: &FocusHandle,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    div()
        .id(id)
        .track_focus(focus)
        .role(Role::Button)
        .aria_label(label.into())
        .flex()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .rounded(px(radius::MD))
        .type_style(&typography::BODY_STRONG)
        .text_color(c.text_secondary)
        .cursor_pointer()
        .hover(move |s| s.bg(c.bg_hover).text_color(c.text_primary))
        .focus_glow(theme)
        .child(glyph.into())
}
