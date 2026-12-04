//! One-of-a-few choices drawn in a row (§9 Segmented control, swatches).
//!
//! - [`segmented`] holds [`segment`]s: a recessed track with the chosen
//!   option raised on it (Allow / Inherit / Deny, Light / Dark);
//! - [`swatch`]: a colour to choose, ringed while chosen.
//!
//! Both are radio groups: wrap the group in [`crate::focus::roving`] and
//! give each option its handle with `focusable`.

use gpui::{
    Div, ElementId, Hsla, IntoElement, RenderOnce, Role, SharedString, Stateful, Toggled, Window,
    div, prelude::*, px,
};

use crate::icon::{self, Icon};
use crate::press::{Feel, Press, deeper, pressable_element};
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{Elevation, radius, space};
use crate::typography::{self, TypographyExt};

/// The track of a segmented control: a radio group named `label`.
pub fn segmented(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(label)
        .flex()
        .flex_none()
        .gap(px(space::S0_5))
        .p(px(space::S0_5))
        .rounded(px(radius::MD))
        .bg(theme.colors.bg_control)
}

/// One option of a segmented control. Build it with [`segment`].
#[derive(IntoElement)]
pub struct Segment {
    base: Stateful<Div>,
    press: Press,
    on: bool,
}

pressable_element!(Segment);

/// An option named `label`, chosen when `on`. Add its text (and an icon)
/// as children.
pub fn segment(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Segment {
    Segment {
        base: div()
            .id(id)
            .role(Role::RadioButton)
            .aria_label(label.into())
            .aria_toggled(if on { Toggled::True } else { Toggled::False }),
        press: Press::default(),
        on,
    }
}

impl RenderOnce for Segment {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let theme: Theme = cx.theme().clone();
        let c = theme.colors;
        let on = self.on;
        let base = self
            .base
            .flex()
            .items_center()
            .justify_center()
            .gap(px(space::S1))
            .h(px(28.0))
            .px(px(space::S2))
            .rounded(px(radius::SM))
            .type_style(if on {
                &typography::BODY_STRONG
            } else {
                &typography::BODY
            })
            .text_color(if on { c.text_primary } else { c.text_secondary })
            .when(on, |d| {
                d.bg(c.bg_raised).shadow(theme.shadow(Elevation::Button))
            });
        let feel = if on {
            Feel::on(c.bg_raised, &theme)
        } else {
            Feel::layer(&theme)
        };
        self.press.wire(base, feel, &theme, window, cx)
    }
}

/// A colour to choose. Build it with [`swatch`].
#[derive(IntoElement)]
pub struct Swatch {
    base: Stateful<Div>,
    press: Press,
    color: Hsla,
    on: bool,
}

pressable_element!(Swatch);

/// A round swatch of `color` named `label`, ringed and ticked when `on`.
pub fn swatch(
    id: impl Into<ElementId>,
    color: Hsla,
    label: impl Into<SharedString>,
    on: bool,
) -> Swatch {
    Swatch {
        base: div()
            .id(id)
            .role(Role::RadioButton)
            .aria_label(label.into())
            .aria_toggled(if on { Toggled::True } else { Toggled::False }),
        press: Press::default(),
        color,
        on,
    }
}

impl RenderOnce for Swatch {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let theme: Theme = cx.theme().clone();
        let c = theme.colors;
        let Self {
            base,
            press,
            color,
            on,
        } = self;
        let base = base
            .size(px(28.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_2()
            .border_color(if on {
                c.text_primary
            } else {
                gpui::transparent_black()
            })
            .child(
                div()
                    .size(px(20.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(color)
                    .when(on, |d| {
                        d.child(icon::icon(Icon::Check, c.text_on_avatar).size(px(12.0)))
                    }),
            );
        // The ring answers the pointer; the colour itself never changes.
        let feel = Feel {
            hover: c.bg_hover,
            pressed: deeper(c.bg_pressed, &theme),
            hover_border: Some(if on { c.text_primary } else { c.border_strong }),
            glow_on: c.bg_app,
            text: false,
        };
        press.wire(base, feel, &theme, window, cx)
    }
}
