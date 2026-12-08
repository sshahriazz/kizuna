//! A popover: small, non-modal content next to the control that opened it.
//!
//! Focus moves to the content's first control. Tab moves through it; Tab
//! past either end, Esc or a click outside closes it, and focus goes back
//! to the trigger (see [`super::Slot`]). Nothing behind it is hovered or
//! scrolled while it is open; it scrolls itself when taller than the window.

use gpui::{
    Animation, AnimationExt, AnyView, App, Bounds, Context, DismissEvent, Entity, EventEmitter,
    FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{Exit, Exits, Kind, Side, attach, layer};
use crate::motion;
use crate::theme::ActiveTheme;
use crate::tokens::{Elevation, radius, space};
use crate::{Dismiss, FocusNext, FocusPrev, NextRegion, PrevRegion};

pub struct Popover {
    label: SharedString,
    trigger: Bounds<Pixels>,
    side: Side,
    content: AnyView,
    container: FocusHandle,
    scroll: ScrollHandle,
    exit: Exit,
}

impl EventEmitter<DismissEvent> for Popover {}

impl Exits for Popover {
    fn exit(&self) -> &Exit {
        &self.exit
    }
}

impl Focusable for Popover {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Popover {
    /// A popover named `label` on `side` of `trigger` (window coordinates)
    /// showing `content`, whose own focus handle gets focus.
    pub fn new<C: Render + Focusable>(
        label: impl Into<SharedString>,
        trigger: Bounds<Pixels>,
        side: Side,
        content: Entity<C>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let first = content.read(cx).focus_handle(cx);
        window.focus(&first, cx);
        Self {
            label: label.into(),
            trigger,
            side,
            content: content.into(),
            container: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            exit: Exit::default(),
        }
    }

    /// Tab moves inside; past either end the popover closes.
    fn tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if forward {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
        if !self.container.contains_focused(window, cx) {
            cx.emit(DismissEvent);
        }
    }
}

impl Render for Popover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Exits fade only (§7.3).
        // The content's controls are its own: Tab can't be kept out of
        // them, so the popover goes at once if Tab gets there.
        self.exit.keep_focus_out(&self.container, window, cx);
        let leaving = self.exit.progress(motion::INSTANT, window, cx);
        if self.exit.is_gone() {
            return div().into_any_element();
        }
        let theme = cx.theme().clone();
        let c = theme.colors;
        let viewport = window.viewport_size();
        let this = cx.entity().downgrade();
        let panel = div()
            .id("popover")
            .debug_selector(|| "popover".into())
            .track_focus(&self.container)
            .key_context("Popover")
            .role(Role::Dialog)
            .aria_label(self.label.clone())
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(DismissEvent)))
            .on_action(cx.listener(|p, _: &FocusNext, w, cx| p.tab(true, w, cx)))
            .on_action(cx.listener(|p, _: &FocusPrev, w, cx| p.tab(false, w, cx)))
            // F6 does not leave an open popover.
            .on_action(|_: &NextRegion, _, _| {})
            .on_action(|_: &PrevRegion, _, _| {})
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .min_w(px(220.0))
            .max_w(px(360.0))
            .max_h(viewport.height - px(2.0 * space::S2))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(space::S3))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_strong)
            .bg(c.bg_overlay)
            .text_color(c.text_primary)
            .shadow(theme.shadow(Elevation::Overlay))
            .child(self.content.clone())
            .when(leaving.is_some(), |p| p.relative().child(Exit::cover()));
        layer(
            Kind::Popover,
            vec![self.scroll.clone()],
            Box::new(move |_, cx| {
                this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
            }),
            &theme,
            window,
            attach(self.trigger, self.side)
                .child(panel.with_animation(
                    "popover-enter",
                    Animation::new(motion::FAST).with_easing(motion::EASE_ENTER.easing()),
                    |d, t| d.opacity(t).mt(px(4.0 * (1.0 - t))),
                ))
                .into_any_element(),
            leaving,
        )
        .into_any_element()
    }
}
