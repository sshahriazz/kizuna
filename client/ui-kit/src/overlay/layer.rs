//! The layer under an overlay (docs/04 §11.2 *Overlays*), drawn by the overlay's own view.
//!
//! An overlay that takes focus covers the window: nothing behind it is hovered, clicked or
//! scrolled; a press outside its panel closes it (unless it is an alert); modal kinds dim the
//! window with the scrim and keep Tab and F6 inside; Esc closes it. A non-modal one closes when
//! Tab or Shift-Tab goes past its ends, and on F6 (only modals trap, §11.2), and focus goes back
//! to its trigger. Leaving, the layer lets the pointer and the wheel through to the window and
//! covers the panel, which fades where it is. Ported from v1's `layer` and `lock_scroll`; the
//! panel wrapper, the keys and the placement moved in here so K15 and K16 draw only panels.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, DismissEvent, DispatchPhase, Empty, EventEmitter,
    FocusHandle, HitboxBehavior, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    ScrollEvent, SharedString, Stateful, Styled as _, Window, anchored, canvas, div, point,
    prelude::FluentBuilder as _,
};

use super::{Kind, Shown, Side, Stage, attach};
use crate::ActiveTheme as _;
use crate::focus;
use crate::shortcuts::actions::{Dismiss, FocusNext, FocusPrev, NextRegion, PrevRegion};

/// Closes the overlay: Esc, a press outside, Tab past its ends.
pub type OnDismiss = Rc<dyn Fn(&mut Window, &mut App)>;

/// An [`OnDismiss`] that emits [`DismissEvent`] from the overlay view `cx` belongs to, which
/// its [`super::Slot`] answers by closing it.
#[must_use]
pub fn dismisser<T: EventEmitter<DismissEvent>>(cx: &Context<T>) -> OnDismiss {
    let this = cx.weak_entity();
    Rc::new(move |_, cx| {
        this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
    })
}

/// Where the panel sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// Next to a control ([`attach`]), moving away from it as it enters.
    Attached { trigger: Bounds<Pixels>, side: Side },
    /// In the middle of the window, moving by its entrance's travel (a dialog rises).
    Centred,
}

/// An overlay's layer and panel wrapper. Build it in the overlay's `render`, after
/// [`Shown::stage`].
pub struct Layer {
    id: SharedString,
    kind: Kind,
    shown: Shown,
    container: FocusHandle,
    on_dismiss: OnDismiss,
    outside_closes: bool,
    place: Place,
    panel: Option<AnyElement>,
}

impl Layer {
    /// The layer of a `kind` overlay whose panel tracks `container` (the overlay's own focus
    /// handle). `id` names the panel (its element id and the tests' selector).
    #[must_use]
    pub fn new(
        id: impl Into<SharedString>,
        kind: Kind,
        shown: &Shown,
        container: &FocusHandle,
        on_dismiss: OnDismiss,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            shown: shown.clone(),
            container: container.clone(),
            on_dismiss,
            outside_closes: true,
            place: Place::Centred,
            panel: None,
        }
    }

    #[must_use]
    pub const fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    /// A press outside doesn't close it (an alert dialog asks a question that needs an
    /// answer); Esc still does.
    #[must_use]
    pub const fn keep_on_outside_press(mut self) -> Self {
        self.outside_closes = false;
        self
    }

    /// The panel: the overlay's surface and everything on it.
    #[must_use]
    pub fn child(mut self, panel: impl IntoElement) -> Self {
        self.panel = Some(panel.into_any_element());
        self
    }

    /// The layer at `stage`, or nothing once the overlay is gone.
    pub fn render(mut self, stage: &Stage, window: &mut Window, cx: &mut App) -> AnyElement {
        if !stage.open {
            self.shown.keep_focus_out(&self.container, window, cx);
        }
        if stage.is_gone() || self.shown.is_gone() {
            return Empty.into_any_element();
        }
        let blocks = self.kind.takes_focus() && stage.open;
        let panel = self.panel.take();
        let wrapper = self.wrapper(panel, stage);
        let content = match self.place {
            Place::Attached { trigger, side } => attach(trigger, side, stage.closer, cx)
                .child(wrapper)
                .into_any_element(),
            Place::Centred => wrapper
                .top(stage.offset.y)
                .left(stage.offset.x)
                .into_any_element(),
        };
        let viewport = window.viewport_size();
        let theme = cx.theme();
        let scrim = stage.scrim.map(|scrim| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(theme.colors.scrim)
                .opacity(scrim.opacity())
        });
        let mut base = div()
            .id("overlay-layer")
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .when(self.place == Place::Centred, |d| {
                d.flex().items_center().justify_center()
            })
            .children(scrim);
        if blocks {
            let dismiss = Rc::clone(&self.on_dismiss);
            let outside_closes = self.outside_closes;
            base = base
                .occlude()
                .child(lock_scroll())
                .on_any_mouse_down(move |_, window, cx| {
                    cx.stop_propagation();
                    if outside_closes {
                        dismiss(window, cx);
                    }
                });
        }
        anchored()
            .position(point(Pixels::ZERO, Pixels::ZERO))
            .child(base.child(content))
            .into_any_element()
    }

    /// The panel's wrapper: its opacity, its keys and focus, the pointer held off what is
    /// behind it, and the cover while it leaves.
    fn wrapper(&self, panel: Option<AnyElement>, stage: &Stage) -> Stateful<gpui::Div> {
        let selector = self.id.clone();
        let wrapper = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .relative()
            .flex_none()
            .occlude()
            .opacity(stage.opacity())
            .children(panel)
            .when(!stage.open, |d| d.child(Shown::cover()));
        if !self.kind.takes_focus() {
            return wrapper;
        }
        let dismiss = Rc::clone(&self.on_dismiss);
        let wrapper = wrapper.on_action(move |_: &Dismiss, window, cx| dismiss(window, cx));
        if self.kind.is_modal() {
            return focus::modal_keys(wrapper, &self.container);
        }
        // Tab moves inside; past either end it closes the overlay.
        let tab = |forward: bool| {
            let (dismiss, container) = (Rc::clone(&self.on_dismiss), self.container.clone());
            move |window: &mut Window, cx: &mut App| {
                if forward {
                    window.focus_next(cx);
                } else {
                    window.focus_prev(cx);
                }
                if !container.contains_focused(window, cx) {
                    dismiss(window, cx);
                }
            }
        };
        let (next, prev) = (tab(true), tab(false));
        // F6 leaves (only modals trap it): it closes the overlay, focus back on its trigger.
        let (f6, shift_f6) = (Rc::clone(&self.on_dismiss), Rc::clone(&self.on_dismiss));
        wrapper
            .track_focus(&self.container)
            .on_action(move |_: &FocusNext, window, cx| next(window, cx))
            .on_action(move |_: &FocusPrev, window, cx| prev(window, cx))
            .on_action(move |_: &NextRegion, window, cx| f6(window, cx))
            .on_action(move |_: &PrevRegion, window, cx| shift_f6(window, cx))
    }
}

/// While an overlay is open nothing behind it scrolls. Paint this in its layer, before its
/// panels:
/// - a wheel or swipe over the layer itself (outside every panel above it, nested overlays'
///   included) is stopped while capturing, before any other view sees it, whatever the hit
///   test or listener order;
/// - over a panel it goes to the panel and any scroll area inside it, which handle it as it
///   bubbles up from the front, and stops here, before it reaches the window behind.
#[must_use]
pub fn lock_scroll() -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        |_, hitbox, window, _| {
            window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble || hitbox.is_hovered_at(e.position, window) {
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A dimmed backdrop over the content behind something that covers it (a pane over the main
/// pane in a narrow window, §7.3 row 3), at `sample`'s opacity (a caller-owned
/// [`Presence`](crate::motion::Presence) on `choreography::scrim`). A press on it
/// (`on_click`) dismisses what it sits under. Not a control: no hover, no Tab stop (Esc
/// dismisses from the keyboard).
#[must_use]
pub fn scrim(
    id: impl Into<gpui::ElementId>,
    sample: &crate::motion::PresenceSample,
    cx: &App,
) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .bg(cx.theme().colors.scrim)
        .opacity(sample.opacity())
}
