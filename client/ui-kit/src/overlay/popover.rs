//! The popover (docs/04 §9.9 *Popover*, §7.3 row 9): a panel of controls next to the control
//! that opened it, `space-1` off and flipping when there is no room; the overlay surface at
//! `radius-lg`, padded `space-3`, `layout-popover-min-width` to `layout-popover-max-width`
//! wide, scrolling itself when taller than 85 % of the window. It moves 4 px away from its
//! trigger as it fades in and fades out where it is.
//!
//! Focus goes to its first control ([`Popover::focus_first`]); Tab past either end, F6, Esc or
//! a press outside closes it, and focus goes back to the trigger (its [`Slot`]). Screen readers
//! hear it as a dialog named by its label. The profile popover, the link dialog and the date
//! picker's popup are popovers: their content is the caller's ([`Popover::new`]).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, DismissEvent, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role,
    ScrollHandle, SharedString, Styled as _, Window, div,
};

use super::surface::{max_height, surface};
use super::{Kind, Layer, Overlay, Place, Shown, Side, Slot, TriggerBounds, dismisser};
use crate::button::preview::row;
use crate::button::{ButtonStyle, button};
use crate::motion::choreography;
use crate::registry::{Component, Scope, Status};
use crate::scroll::scroll_area;
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, TypographyExt as _};

/// Draws a popover's content, each time it renders.
pub type Content = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A popover. Open it in a [`Slot`] with [`Kind::Popover`].
pub struct Popover {
    label: SharedString,
    trigger: Bounds<Pixels>,
    side: Side,
    content: Content,
    first: Option<FocusHandle>,
    shown: Shown,
    container: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<DismissEvent> for Popover {}

impl Focusable for Popover {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Overlay for Popover {
    fn shown(&self) -> &Shown {
        &self.shown
    }

    fn first_focus(&self, _: &App) -> FocusHandle {
        self.first.clone().unwrap_or_else(|| self.container.clone())
    }
}

impl Popover {
    /// A popover named `label` (what screen readers call it: "Link", "Mika Tanaka") on `side`
    /// of `trigger` (where its control was drawn: [`TriggerBounds::get`]), showing what
    /// `content` draws. The content's controls are the caller's, with their own focus handles.
    pub fn new(
        label: impl Into<SharedString>,
        trigger: Bounds<Pixels>,
        side: Side,
        content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            label: label.into(),
            trigger,
            side,
            content: Rc::new(content),
            first: None,
            shown: Shown::new(),
            container: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    /// Where focus goes as it opens: its first control (the popover itself without one).
    #[must_use]
    pub fn focus_first(mut self, handle: &FocusHandle) -> Self {
        self.first = Some(handle.clone());
        self
    }

    /// Names it `label` from now on (what it shows came: "Someone" became "Mei Chen").
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        let label = label.into();
        if label != self.label {
            self.label = label;
            cx.notify();
        }
    }
}

impl Render for Popover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let entrance = choreography::popover(&theme.motion, self.side.toward());
        let stage = self.shown.stage(Kind::Popover, &entrance, window, cx);
        let draw = Rc::clone(&self.content);
        let content = draw(window, cx);
        // Taller than 85 % of the window, its content scrolls inside its padding.
        let tallest = max_height(window, &theme) - theme.space.s3 * 2.;
        let panel = surface(Kind::Popover, &theme)
            .flex()
            .flex_col()
            .min_w(theme.layout.popover_min_width)
            .max_w(theme.layout.popover_max_width)
            .p(theme.space.s3)
            .rounded(theme.radius.lg)
            .child(
                scroll_area("popover-scroll")
                    .track(&self.scroll)
                    .max_height(tallest)
                    .contain()
                    .child(content),
            );
        let place = Place::Attached {
            trigger: self.trigger,
            side: self.side,
        };
        Layer::new(
            "popover",
            Kind::Popover,
            &self.shown,
            &self.container,
            dismisser(cx),
        )
        .place(place)
        .role(Role::Dialog, self.label.clone())
        .child(panel)
        .render(&stage, window, cx)
    }
}

/// The preview's state: the slot, the trigger and the popover's two controls.
struct Host {
    slot: Slot<Popover>,
    root: FocusHandle,
    trigger: (FocusHandle, TriggerBounds),
    controls: [FocusHandle; 2],
    copied: bool,
}

impl Host {
    fn new(cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        Self {
            slot: Slot::new(&root),
            root,
            trigger: (cx.focus_handle().tab_stop(true), TriggerBounds::new()),
            controls: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
            copied: false,
        }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = cx.weak_entity();
        let [copy, open] = self.controls.clone();
        let first = copy.clone();
        let trigger = self.trigger.1.get();
        self.slot.open(
            Kind::Popover,
            |host: &mut Self| &mut host.slot,
            move |_, cx| {
                let content = move |_: &mut Window, cx: &mut App| {
                    let copied = host.upgrade().is_some_and(|h| h.read(cx).copied);
                    link_card(&host, &copy, &open, copied, cx)
                };
                Popover::new("Link", trigger, Side::Below, content, cx).focus_first(&first)
            },
            window,
            cx,
        );
    }
}

/// The link popover's content: the address, and copying or opening it.
fn link_card(
    host: &gpui::WeakEntity<Host>,
    copy: &FocusHandle,
    open: &FocusHandle,
    copied: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let on_copy = {
        let host = host.clone();
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            host.update(cx, |h, cx| {
                h.copied = true;
                cx.notify();
            })
            .ok();
        }
    };
    let on_open = {
        let host = host.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            host.update(cx, |h, cx| {
                h.slot.close(window, cx);
                cx.notify();
            })
            .ok();
        }
    };
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s3)
        .child(
            div()
                .type_style(&theme.text.small)
                .text_color(theme.colors.text_secondary)
                .child("example.com/design/reviews"),
        )
        .child(
            div()
                .flex()
                .gap(theme.space.s2)
                .child(
                    button("popover-copy", if copied { "Copied" } else { "Copy link" })
                        .variant(ButtonStyle::Secondary)
                        .focusable(copy)
                        .on_click(on_copy),
                )
                .child(
                    button("popover-open", "Open")
                        .variant(ButtonStyle::Primary)
                        .focusable(open)
                        .on_click(on_open),
                ),
        )
        .into_any_element()
}

impl Component for Popover {
    const NAME: &'static str = "Popover";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A panel of controls next to the control that opened \
        it, flipping when there is no room and scrolling when taller than most of the window. \
        Focus goes to its first control; Tab past its ends, Esc or a press outside closes it, \
        and focus goes back to the trigger.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let host: Entity<Host> =
            window.use_keyed_state("popover-preview-host", cx, |_, cx| Host::new(cx));
        let theme = Arc::clone(cx.theme());
        let (root, (focus, bounds)) = {
            let h = host.read(cx);
            (h.root.clone(), h.trigger.clone())
        };
        let overlay = host.update(cx, |h, _| h.slot.render());
        let open = {
            let host = host.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                host.update(cx, |h, cx| h.open(window, cx));
            }
        };
        let trigger = div()
            .relative()
            .child(
                button("popover-open-link", "Link details")
                    .variant(ButtonStyle::Secondary)
                    .focusable(&focus)
                    .on_click(open),
            )
            .child(bounds.track());
        div()
            .track_focus(&root)
            .child(row(
                "Live: opens below its button; Tab past its ends, Esc or a press outside closes \
                 it",
                [trigger],
                &theme,
            ))
            .children(overlay)
            .into_any_element()
    }
}
