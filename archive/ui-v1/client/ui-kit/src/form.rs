//! Forms (slice 1.10): a visible label over each field, a hint under it, and
//! a checklist of rules that tick as people type (a new channel name's rules).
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

/// A setting: its `label` (and a line `about` it) on the left, its
/// `control` on the right; the control drops under the text when narrow.
pub fn setting_row(
    label: impl Into<SharedString>,
    about: Option<SharedString>,
    control: impl IntoElement,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(space::S3))
        .child(
            div()
                .flex_1()
                .min_w(px(200.0))
                .flex()
                .flex_col()
                .gap(px(space::S0_5))
                .child(
                    div()
                        .type_style(&typography::BODY)
                        .text_color(theme.colors.text_primary)
                        .child(label.into()),
                )
                .children(about.map(|a| {
                    div()
                        .type_style(&typography::SMALL)
                        .text_color(theme.colors.text_secondary)
                        .child(a)
                })),
        )
        .child(div().flex_none().child(control))
}

/// A switch with a [`hint`] under its
/// label, lined up with the label rather than the control.
pub fn with_hint(
    control: impl IntoElement,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(space::S0_5))
        .child(control)
        .child(hint(id, text, theme).pl(px(crate::choice::TRACK_W + space::S2)))
}

/// [`with_hint`] under a checkbox or radio button: the hint lines up with
/// its label, past the 16-px box.
pub fn with_hint_under_mark(
    control: impl IntoElement,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(space::S0_5))
        .child(control)
        .child(hint(id, text, theme).pl(px(crate::choice::MARK + space::S2)))
}

/// A value you can read and copy but not edit (an invite link, a webhook
/// URL): a field-sized box on `bg-sunken`; put a Copy button after it.
pub fn copy_field(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    mono: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let c = theme.colors;
    let value = value.into();
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(value.clone())
        .flex_1()
        .min_w_0()
        .h(px(32.0))
        .px(px(space::S3))
        .flex()
        .items_center()
        .rounded(px(crate::tokens::radius::MD))
        .border_1()
        .border_color(c.border_subtle)
        .bg(c.bg_sunken)
        .type_style(if mono {
            &typography::CODE
        } else {
            &typography::BODY
        })
        .text_color(c.text_primary)
        .child(div().min_w_0().truncate().child(value))
}

/// The frame a field sits in when the frame is the field's whole card (the
/// composer): raised; while `focused`, ringed in the accent and lifted.
pub fn field_frame(id: impl Into<ElementId>, focused: bool, theme: &Theme) -> Stateful<Div> {
    let c = theme.colors;
    let mut lift = theme.shadow(crate::Elevation::Raised);
    if focused {
        lift = theme.shadow(crate::Elevation::FocusGlow);
        lift.extend(theme.shadow(crate::Elevation::Lifted));
    }
    div()
        .id(id)
        .flex()
        .flex_col()
        .rounded(px(crate::tokens::radius::LG))
        .bg(c.bg_raised)
        .border_1()
        .border_color(if focused {
            c.focus_ring
        } else {
            c.border_strong
        })
        .shadow(lift)
}

/// A button drawn as a field (search in the sidebar): an icon and the
/// `placeholder` in `text-muted`, then what is added (a keycap). Named
/// `label`; it opens the real field (a switcher, a picker) when clicked.
#[derive(gpui::IntoElement)]
pub struct FieldTrigger {
    base: Stateful<Div>,
    press: crate::press::Press,
}

crate::press::pressable_element!(FieldTrigger);

/// A field-looking button named `label`.
pub fn field_trigger(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: Icon,
    placeholder: impl Into<SharedString>,
    theme: &Theme,
) -> FieldTrigger {
    let muted = theme.colors.text_muted;
    FieldTrigger {
        base: div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.into())
            .child(icon::icon(icon, muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(placeholder.into()),
            ),
        press: crate::press::Press::default(),
    }
}

impl gpui::RenderOnce for FieldTrigger {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        use crate::theme::ActiveTheme;
        let theme: Theme = cx.theme().clone();
        let c = theme.colors;
        let base = self
            .base
            .flex()
            .items_center()
            .gap(px(space::S2))
            .h(px(32.0))
            .px(px(space::S2))
            .rounded(px(crate::tokens::radius::MD))
            .border_1()
            .border_color(c.border_subtle)
            .bg(c.bg_app)
            .type_style(&typography::SMALL)
            .text_color(c.text_muted);
        let feel = crate::press::Feel {
            hover_border: Some(c.border_strong),
            ..crate::press::Feel::on(c.bg_app, &theme)
        };
        self.press.wire(base, feel, &theme, window, cx)
    }
}
