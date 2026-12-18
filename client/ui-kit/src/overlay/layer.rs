//! The layer under an overlay (docs/04 §11.2 *Overlays*), drawn by the overlay's own view.
//!
//! An overlay that takes focus covers the window: nothing behind it is hovered, clicked or
//! scrolled; a press outside its panel closes it (unless it is an alert); modal kinds dim the
//! window with the scrim, keep Tab and F6 inside and are announced as modal; Esc closes it. A
//! non-modal one closes when Tab or Shift-Tab goes past its ends, and on F6, which goes on to
//! the next pane (only modals trap, §11.2); focus goes back to its trigger. Leaving, the layer
//! lets the pointer and the wheel through to the window, and the panel, fading where it is,
//! takes no presses but lets the wheel through. Ported from v1's `layer` and `lock_scroll`; the
//! panel wrapper, the keys, the role and the placement moved in here so K15 and K16 draw only
//! panels.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, DismissEvent, DispatchPhase, Empty, EventEmitter,
    FocusHandle, HitboxBehavior, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Role, ScrollEvent, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, anchored, canvas, div, point, prelude::FluentBuilder as _,
};

use super::place::short_of;
use super::{Kind, Shown, Side, Stage, attach};
use crate::ActiveTheme as _;
use crate::responsive::{SizeClass, WindowClass};
use crate::shortcuts::actions::Dismiss;
use crate::{focus, press};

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

/// How far down the window an [`Place::Upper`] panel's top sits: a fifth of its height
/// (docs/04 §9.9 "Quick switcher": not a token, the page's own words).
const UPPER_FRACTION: f32 = 0.2;

/// Where the panel sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// Next to a control ([`attach`]), moving away from it as it enters. GPUI decides the side
    /// at its resting place, so an overlay that only overflows during its entrance never flips
    /// mid-way; it moves away from its trigger on whichever side it is drawn.
    Attached { trigger: Bounds<Pixels>, side: Side },
    /// In the middle of the window, moving by its entrance's travel (a dialog rises).
    Centred,
    /// Centred across the window, its top a fifth of the window's height down (the quick
    /// switcher, docs/04 §9.9): it stays put as its results grow and shrink. Moves by its
    /// entrance's travel.
    Upper,
    /// A sheet (docs/04 §9.9 *Sheet*): against the window's right edge, full height and
    /// `size-sheet` wide; in compact windows against its bottom edge, full width and
    /// `compact-sheet-height-fraction` tall. It moves by the stage's offset (its slide).
    Edge,
    /// The toasts' corner (§9.9 *Toast*): bottom right, `toast-window-margin` in from the
    /// window's edges.
    Corner,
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
    nested: bool,
    place: Place,
    role: Option<(Role, SharedString)>,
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
            nested: false,
            place: Place::Centred,
            role: None,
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

    /// Drawn over an open overlay whose layer already holds the window (a submenu over its
    /// menu): no layer of its own, so the overlay under it keeps its hover and its presses, and
    /// a press outside both reaches that one's layer, which closes it (and this with it).
    #[must_use]
    pub const fn within_overlay(mut self) -> Self {
        self.nested = true;
        self
    }

    /// What screen readers call the panel: its role (a dialog's, a menu's) and its name. A
    /// modal kind needs one, and is announced as modal.
    #[must_use]
    pub fn role(mut self, role: Role, label: impl Into<SharedString>) -> Self {
        self.role = Some((role, label.into()));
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
        let blocks = self.kind.takes_focus() && stage.open && !self.nested;
        let panel = self.panel.take();
        let wrapper = self.wrapper(panel, stage);
        let viewport = window.viewport_size();
        let compact = WindowClass::of(window, cx).width == SizeClass::Compact;
        let content = match self.place {
            Place::Attached { trigger, side } => {
                // Attached at its resting place (no `closer`), so GPUI's flip doesn't change as
                // it enters; it is drawn short of that place on whichever side it landed.
                let at = short_of(side.toward_when(self.shown.flipped()), stage.closer);
                let shown = self.shown.clone();
                let seen = canvas(
                    move |bounds, _, _| shown.set_flipped(side.flipped(bounds, trigger)),
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full();
                attach(trigger, side, Pixels::ZERO, cx)
                    .child(wrapper.top(at.y).left(at.x).child(seen))
                    .into_any_element()
            }
            Place::Edge => {
                let layout = &cx.theme().layout;
                let sized = if compact {
                    wrapper
                        .w_full()
                        .h(viewport.height * layout.compact_sheet_height_fraction)
                } else {
                    wrapper.h_full().w(cx.theme().size.sheet)
                };
                sized
                    .top(stage.offset.y)
                    .left(stage.offset.x)
                    .into_any_element()
            }
            Place::Centred | Place::Upper | Place::Corner => wrapper
                .top(stage.offset.y)
                .left(stage.offset.x)
                .into_any_element(),
        };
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
            .map(|d| match self.place {
                Place::Centred => d.flex().items_center().justify_center(),
                Place::Upper => d
                    .flex()
                    .flex_col()
                    .items_center()
                    .pt(viewport.height * UPPER_FRACTION),
                Place::Edge if compact => d.flex().flex_col().justify_end(),
                Place::Edge => d.flex().justify_end(),
                Place::Corner => d
                    .flex()
                    .flex_col()
                    .justify_end()
                    .items_end()
                    .p(theme.layout.toast_window_margin),
                Place::Attached { .. } => d,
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

    /// The panel's wrapper: its role, opacity, keys and focus; the pointer held off what is
    /// behind it, and while it leaves, presses held off it but the wheel let through.
    fn wrapper(&self, panel: Option<AnyElement>, stage: &Stage) -> Stateful<gpui::Div> {
        debug_assert!(
            !self.kind.is_modal() || self.role.is_some(),
            "a modal overlay needs a role and a label (Layer::role)"
        );
        let selector = self.id.clone();
        // A tooltip never takes the pointer: drawn over its trigger (flipped, or in a cramped
        // window) it would unhover it, hide, and show again (docs/04 §9.9 *Tooltip*).
        let passes_pointer = self.kind == Kind::Tooltip;
        let mut wrapper = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .relative()
            .flex_none()
            .opacity(stage.opacity())
            .children(panel)
            .map(|d| {
                if passes_pointer {
                    d
                } else if stage.open {
                    d.occlude()
                } else {
                    d.block_mouse_except_scroll().child(Shown::cover())
                }
            });
        if let Some((role, label)) = &self.role {
            wrapper = wrapper.role(*role).aria_label(label.clone());
            if self.kind.is_modal() {
                wrapper = press::modal(wrapper);
            }
        }
        if !self.kind.takes_focus() {
            return wrapper;
        }
        let dismiss = Rc::clone(&self.on_dismiss);
        let wrapper = wrapper.on_action(move |_: &Dismiss, window, cx| dismiss(window, cx));
        if self.kind.is_modal() {
            focus::modal_keys(wrapper, &self.container)
        } else {
            focus::leave_keys(wrapper, &self.container, &self.on_dismiss)
        }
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
