//! The tooltip's own view: its panel on the overlay layer, on its control's side ([`Tip::side`]),
//! fading in and out by §7.3 row 11 (instant under reduce motion). Its control keeps it
//! ([`super::tooltip`]); it takes no focus and no pointer.

use std::rc::Rc;

use gpui::{
    App, Context, Div, FocusHandle, IntoElement, ParentElement as _, Render, Styled as _, Window,
    div, prelude::FluentBuilder as _,
};

use super::Tip;
use crate::motion::choreography;
use crate::overlay::surface::surface;
use crate::overlay::{Kind, Layer, Place, Shown, TriggerBounds};
use crate::shortcuts::key_caps;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A tooltip showing next to its control.
pub struct Tooltip {
    tip: Tip,
    trigger: TriggerBounds,
    shown: Shown,
    /// The layer asks for one; a tooltip never takes focus.
    container: FocusHandle,
}

impl Tooltip {
    pub(super) fn new(tip: Tip, trigger: TriggerBounds, cx: &mut Context<Self>) -> Self {
        Self {
            tip,
            trigger,
            shown: Shown::new(),
            container: cx.focus_handle(),
        }
    }

    pub(super) const fn shown(&self) -> &Shown {
        &self.shown
    }

    /// Says `tip` from now on (its control's name or keys changed while it showed).
    pub(super) fn say(&mut self, tip: Tip, cx: &mut Context<Self>) {
        if self.tip != tip {
            self.tip = tip;
            cx.notify();
        }
    }
}

/// The tooltip's panel saying `tip`: drawn by the live tooltip and by the Gallery's stills.
pub(super) fn panel(tip: &Tip, cx: &App) -> Div {
    let theme = cx.theme();
    let c = &theme.colors;
    let caps = tip.shortcut.map(|id| key_caps(cx, id)).unwrap_or_default();
    let line = div()
        .flex()
        .items_center()
        .gap(theme.space.s2)
        .child(div().min_w_0().child(tip.text.clone()))
        .when(!caps.is_empty(), |d| {
            d.child(div().flex().flex_none().gap(theme.space.s1).children(caps))
        });
    surface(Kind::Tooltip, theme)
        .flex()
        .flex_col()
        .max_w(theme.layout.tooltip_max_width)
        .px(theme.space.s2)
        .py(theme.space.s1)
        .rounded(theme.radius.xs)
        .type_style(&theme.text.small)
        .text_color(c.text_primary)
        .child(line)
        .children(
            tip.reason
                .clone()
                .map(|reason| div().text_color(c.text_secondary).child(reason)),
        )
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entrance = choreography::tooltip(&cx.theme().motion);
        let stage = self.shown.stage(Kind::Tooltip, &entrance, window, cx);
        let place = Place::Attached {
            trigger: self.trigger.get(),
            side: self.tip.placed(),
        };
        Layer::new(
            "tooltip",
            Kind::Tooltip,
            &self.shown,
            &self.container,
            Rc::new(|_, _| {}),
        )
        .place(place)
        .child(panel(&self.tip, cx))
        .render(&stage, window, cx)
    }
}
