//! Toolbars (§9 Toolbars).
//!
//! - [`floating`]: a small bar that floats over what it acts on (a
//!   message's actions on hover), on the overlay surface, fading in;
//! - [`tool`]: an icon in it. Tools are not Tab stops: the keyboard acts
//!   on the focused item through its own shortcuts, which the tools name in
//!   their tooltips and `aria-keyshortcuts`;
//! - [`actions`]: a row of buttons, right-aligned (a form's Cancel / Save);
//! - [`action_bar`]: [`actions`] at the foot of a pane, ruled off above,
//!   with a line of text on the left.

use gpui::{
    Animation, AnimationExt as _, Div, ElementId, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, Stateful, Styled, Window, div, prelude::*, px,
};

use crate::icon::{self, Icon};
use crate::motion;
use crate::press::{Feel, Press, pressable_element};
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{Elevation, radius, space};

/// A floating toolbar named `label`, placed by the caller (`absolute`,
/// `top`, `right`). It fades and settles in when it appears.
pub fn floating(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> impl IntoElement + ParentElement + Styled {
    let id: ElementId = id.into();
    let c = theme.colors;
    FloatingBar {
        enter: ElementId::NamedChild(std::sync::Arc::new(id.clone()), "enter".into()),
        base: div()
            .id(id)
            .role(Role::Toolbar)
            .aria_label(label.into())
            .flex()
            .gap(px(space::S0_5))
            .p(px(space::S0_5))
            .rounded(px(radius::LG))
            .bg(c.bg_overlay)
            .border_1()
            .border_color(c.border_strong)
            .shadow(theme.shadow(Elevation::Overlay)),
    }
}

#[derive(IntoElement)]
struct FloatingBar {
    enter: ElementId,
    base: Stateful<Div>,
}

impl Styled for FloatingBar {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        Styled::style(&mut self.base)
    }
}

impl ParentElement for FloatingBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.base.extend(elements);
    }
}

impl RenderOnce for FloatingBar {
    fn render(self, _: &mut Window, _: &mut gpui::App) -> impl IntoElement {
        self.base.with_animation(
            self.enter,
            Animation::new(motion::FAST).with_easing(motion::EASE_ENTER.easing()),
            |d, t| d.opacity(t),
        )
    }
}

/// An icon in a [`floating`] toolbar. Build it with [`tool`].
#[derive(IntoElement)]
pub struct Tool {
    base: Stateful<Div>,
    press: Press,
    icon: Icon,
    tip: Option<SharedString>,
}

pressable_element!(Tool);

/// A 28-px icon tool named `label`.
pub fn tool(id: impl Into<ElementId>, icon: Icon, label: impl Into<SharedString>) -> Tool {
    Tool {
        base: div().id(id).role(Role::Button).aria_label(label.into()),
        press: Press::default(),
        icon,
        tip: None,
    }
}

impl Tool {
    /// A tooltip on hover: its name, or why it is unavailable. Tools are
    /// not Tab stops, so it shows for the pointer only; screen readers
    /// hear the tool's name.
    #[must_use]
    pub fn tip(mut self, text: impl Into<SharedString>) -> Self {
        self.tip = Some(text.into());
        self
    }
}

impl RenderOnce for Tool {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let theme: Theme = cx.theme().clone();
        let base = self
            .base
            .when_some(self.tip, |d, tip| {
                d.tooltip(move |_, cx| {
                    let tip = tip.clone();
                    cx.new(|_| crate::overlay::TooltipView::new(tip, None))
                        .into()
                })
                .tooltip_show_delay(crate::overlay::tooltip::DELAY)
            })
            .size(px(28.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::SM))
            .child(icon::icon(self.icon, theme.colors.text_secondary));
        self.press
            .wire(base, Feel::layer(&theme), &theme, window, cx)
    }
}

/// Buttons in a row, right-aligned, `space-2` apart; wraps when narrow.
pub fn actions() -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(px(space::S2))
}

/// The foot of a pane: a rule above, `text` (if any) on the left, then the
/// buttons added.
pub fn action_bar(text: Option<SharedString>, theme: &Theme) -> Div {
    let c = theme.colors;
    div()
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(space::S2))
        .px(px(space::S4))
        .py(px(space::S3))
        .border_t_1()
        .border_color(c.border_subtle)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .children(text.map(|t| crate::text::muted(t, theme).truncate())),
        )
}
