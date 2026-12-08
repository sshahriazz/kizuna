//! Tooltips: a control's name and shortcut, on hover (after 400 ms) and at
//! once on keyboard focus, so people who use the keyboard see them too.
//! Esc hides one shown by focus (WCAG 1.4.13); it comes back on the next
//! focus. Tooltips sit over everything and never take focus; screen readers
//! already hear the name and shortcut from the control itself.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    Styled, Window, canvas, deferred, div, prelude::*, px,
};

use super::{Side, TOOLTIPS, attach};
use crate::Dismiss;
use crate::shortcut_sheet::keycap;
use crate::theme::ActiveTheme;
use crate::tokens::{Elevation, radius, space};
use crate::typography::{self, TypographyExt};

/// Hover delay before a tooltip shows (§8).
pub const DELAY: Duration = Duration::from_millis(400);

/// The tooltip itself: Caption text and an optional key cap.
pub struct TooltipView {
    label: SharedString,
    keys: Option<SharedString>,
}

impl TooltipView {
    #[must_use]
    pub fn new(label: SharedString, keys: Option<SharedString>) -> Self {
        Self { label, keys }
    }
}

fn body(label: SharedString, keys: Option<SharedString>, cx: &App) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme().clone();
    let c = theme.colors;
    div()
        .id("tooltip")
        .debug_selector(|| "tooltip".into())
        .role(Role::Tooltip)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .gap(px(space::S1_5))
        .px(px(space::S2))
        .py(px(space::S1))
        .rounded(px(radius::SM))
        .border_1()
        .border_color(c.border_strong)
        .bg(c.bg_overlay)
        .text_color(c.text_primary)
        .type_style(&typography::CAPTION)
        .shadow(theme.shadow(Elevation::Overlay))
        .child(label)
        .children(keys.map(|k| keycap(k, &theme)))
}

impl Render for TooltipView {
    fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        body(self.label.clone(), self.keys.clone(), cx)
    }
}

#[derive(Default)]
struct TipState {
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Esc hid the focus tooltip; shown again on the next focus.
    hidden: Rc<Cell<bool>>,
}

/// `child`, a control focused through `focus`, with a tooltip naming it
/// (`label`) and its shortcut (`keys`, as key caps).
pub fn tooltip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    keys: Option<SharedString>,
    focus: &FocusHandle,
    child: impl IntoElement,
) -> Tip {
    Tip {
        id: id.into(),
        label: label.into(),
        keys,
        focus: focus.clone(),
        child: child.into_any_element(),
    }
}

#[derive(IntoElement)]
pub struct Tip {
    id: ElementId,
    label: SharedString,
    keys: Option<SharedString>,
    focus: FocusHandle,
    child: AnyElement,
}

impl RenderOnce for Tip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| TipState::default());
        let (bounds, hidden) = {
            let s = state.read(cx);
            (s.bounds.clone(), s.hidden.clone())
        };
        let focused = self.focus.is_focused(window);
        if !focused {
            hidden.set(false);
        }
        let show = focused && window.last_input_was_keyboard() && !hidden.get();
        let (label, keys) = (self.label.clone(), self.keys.clone());
        let on_focus = show.then(|| {
            deferred(attach(bounds.get(), Side::BelowCentred).child(body(
                label.clone(),
                keys.clone(),
                cx,
            )))
            .with_priority(TOOLTIPS)
        });
        let record = bounds.clone();
        div()
            .id(self.id)
            .relative()
            .flex_none()
            .tooltip(move |_, cx| {
                let (label, keys) = (label.clone(), keys.clone());
                cx.new(|_| TooltipView::new(label, keys)).into()
            })
            .tooltip_show_delay(DELAY)
            .on_action(move |_: &Dismiss, window, cx| {
                if show {
                    hidden.set(true);
                    window.refresh();
                } else {
                    cx.propagate();
                }
            })
            .child(self.child)
            .child(
                canvas(move |b, _, _| record.set(b), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .children(on_focus)
    }
}
