//! Overlays (slice 1.6): one system for everything drawn over the window:
//! menus, popovers, tooltips, dialogs, sheets and toasts.
//!
//! - **Stacking** ([`priority`]): menus, popovers, dialogs and sheets stack
//!   in the order they opened (a menu opened from a dialog sits over it);
//!   toasts sit over all of those and tooltips over everything.
//! - **Placement** ([`attach`]): next to the control that opened it, 4 px
//!   off, flipping to the other side when there is no room, and 8 px inside
//!   the window.
//! - **The layer** ([`layer`]): an overlay that takes focus covers the
//!   window with a layer: nothing behind it is hovered, clicked or scrolled
//!   ([`lock_scroll`]); a click on the layer closes the overlay. Modal ones
//!   (dialogs, sheets) dim the window with `scrim` and trap Tab.
//! - **Focus** ([`Slot`]): focus moves into the overlay when it opens and
//!   goes back to what had it when it closes. Esc closes the topmost
//!   overlay (the one with focus).
//! - **Screen readers**: dialogs and sheets are modal dialogs; toasts are
//!   polite live regions (errors assertive); tooltips name their control.

pub mod dialog;
pub mod popover;
pub mod toast;
pub mod tooltip;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, DismissEvent, DispatchPhase, Entity, EventEmitter, Global,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, ScrollEvent, ScrollHandle,
    Styled, Subscription, Window, anchored, canvas, deferred, div, point, px,
};

pub use dialog::{Dialog, DialogAction, DialogEvent, Shape};
pub use popover::Popover;
pub use toast::{Toast, Toaster, Tone};
pub use tooltip::{TooltipView, tooltip};

use crate::focus::FocusReturn;
use crate::theme::Theme;
use crate::tokens::{Elevation, space};

/// What an overlay is: its elevation, whether it is modal and takes focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The name (and shortcut) of a control, on hover or keyboard focus.
    Tooltip,
    /// A list of actions (context menu, dropdown menu, block menu).
    Menu,
    /// Small, non-modal content next to its trigger (link dialog, pickers).
    Popover,
    /// A modal question or task in the middle of the window.
    Dialog,
    /// A modal panel from the window's side (bottom on compact windows).
    Sheet,
    /// A short message in the bottom-right corner.
    Toast,
}

impl Kind {
    #[must_use]
    pub fn elevation(self) -> Elevation {
        match self {
            Self::Dialog | Self::Sheet => Elevation::Modal,
            _ => Elevation::Overlay,
        }
    }

    /// Dims the window behind it and keeps Tab inside.
    #[must_use]
    pub fn is_modal(self) -> bool {
        matches!(self, Self::Dialog | Self::Sheet)
    }

    /// Moves focus into itself when it opens.
    #[must_use]
    pub fn takes_focus(self) -> bool {
        !matches!(self, Self::Tooltip | Self::Toast)
    }
}

/// Paint priority of the overlays that stack by opening order.
const STACKED: usize = 1_000;
/// Toasts: over every menu, popover, dialog and sheet.
pub const TOASTS: usize = 1 << 40;
/// Tooltips: over everything.
pub const TOOLTIPS: usize = TOASTS + 1;

/// How many overlays have opened (app-wide): each new one stacks higher.
#[derive(Default)]
struct Stacking(usize);

impl Global for Stacking {}

/// A stacking position above every overlay opened before.
pub fn next_z(cx: &mut App) -> usize {
    let stacking = cx.default_global::<Stacking>();
    stacking.0 += 1;
    stacking.0
}

/// The paint priority of an overlay of `kind` at stacking position `z`
/// (from [`next_z`]; ignored for toasts and tooltips).
#[must_use]
pub fn priority(kind: Kind, z: usize) -> usize {
    match kind {
        Kind::Toast => TOASTS,
        Kind::Tooltip => TOOLTIPS,
        _ => STACKED + z,
    }
}

/// Which side of its trigger an overlay opens on (before flipping).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Below, left edges aligned (dropdowns, popovers).
    Below,
    /// Above, left edges aligned.
    Above,
    /// To the right, top edges aligned (submenus).
    After,
    /// Below, centred (tooltips).
    BelowCentred,
}

/// An `anchored` element next to `trigger` (window coordinates) on `side`,
/// 4 px off it. It flips to the opposite side when that fits better and
/// stays 8 px inside the window.
#[must_use]
pub fn attach(trigger: Bounds<Pixels>, side: Side) -> gpui::Anchored {
    use gpui::Anchor;
    let gap = px(space::S1);
    let (anchor, corner, offset) = match side {
        Side::Below => (Anchor::TopLeft, Anchor::BottomLeft, point(px(0.0), gap)),
        Side::Above => (Anchor::BottomLeft, Anchor::TopLeft, point(px(0.0), -gap)),
        Side::After => (Anchor::TopLeft, Anchor::TopRight, point(gap, px(0.0))),
        Side::BelowCentred => (Anchor::TopCenter, Anchor::BottomCenter, point(px(0.0), gap)),
    };
    anchored()
        .anchor(anchor)
        .attach(trigger, corner)
        .offset(offset)
        .snap_to_window_with_margin(px(space::S2))
}

/// Where a control was drawn last frame (window coordinates), so an
/// overlay can open next to it, from the keyboard too.
#[derive(Clone, Default)]
pub struct TriggerBounds(Rc<Cell<Bounds<Pixels>>>);

impl TriggerBounds {
    #[must_use]
    pub fn get(&self) -> Bounds<Pixels> {
        self.0.get()
    }

    /// Add as a child of the control (it fills it, draws nothing).
    #[must_use]
    pub fn track(&self) -> impl IntoElement + use<> {
        let cell = self.0.clone();
        canvas(move |bounds, _, _| cell.set(bounds), |_, (), _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full()
    }
}

/// While an overlay is open nothing else scrolls. Paint this with it,
/// before its panels (`panels`, the overlay's own boxes):
/// - a wheel or swipe outside the panels is stopped while capturing,
///   before any other view sees it, whatever the hit test or listener order;
/// - over a panel it goes to the panel and any scroll area inside it (a
///   dialog's list, a picker's options), which handle it as it bubbles up
///   from the front, and stops here, before it reaches the window behind.
pub fn lock_scroll(panels: Vec<ScrollHandle>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event(move |e: &ScrollEvent, phase, _, cx| {
                let over_panel = panels.iter().any(|s| s.bounds().contains(&e.position));
                if phase == DispatchPhase::Bubble || !over_panel {
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Called when the layer around an overlay is pressed (outside the overlay).
pub type OnOutside = Box<dyn Fn(&mut Window, &mut App)>;

/// The full-window layer of an overlay that takes focus, with `content`
/// (whose panels stop their own mouse-downs) on it. `panels` scroll
/// themselves; nothing else does. Modal kinds dim the window.
///
/// `leaving`: how far through its [`Exit`] the overlay is. Leaving, the
/// layer fades with what is on it and lets the pointer and the wheel
/// through to the window (the overlay's panel takes [`Exit::cover`]).
pub fn layer(
    kind: Kind,
    panels: Vec<ScrollHandle>,
    on_outside: OnOutside,
    theme: &Theme,
    window: &Window,
    content: AnyElement,
    leaving: Option<f32>,
) -> impl IntoElement + use<> {
    let viewport = window.viewport_size();
    let base = div()
        .id("overlay-layer")
        .w(viewport.width)
        .h(viewport.height)
        .when(kind.is_modal(), |d| d.bg(theme.colors.scrim));
    let base = match leaving {
        Some(t) => base.opacity(1.0 - t),
        None => {
            base.occlude()
                .child(lock_scroll(panels))
                .on_any_mouse_down(move |_, window, cx| {
                    cx.stop_propagation();
                    on_outside(window, cx);
                })
        }
    };
    anchored()
        .position(point(px(0.0), px(0.0)))
        .child(base.child(content))
}

/// An overlay closing (§7.3 "exits fade"): for a moment after it closes it
/// stays on screen, fading, so it doesn't vanish in a blink. Meanwhile it
/// takes no input: focus has already gone back, the window behind it gets
/// the pointer again, and its panel is covered so nothing in it can be
/// pressed twice. Then it is gone. Under reduce motion it goes at once.
///
/// Every overlay a [`Slot`] holds keeps one ([`Exits`]); the slot starts it
/// and stops drawing the overlay once it is gone.
///
/// **Focus.** A fading overlay is not somewhere Tab goes: its own controls
/// draw with [`Exit::handle`] (out of the Tab order), and one holding
/// someone else's controls (a popover's content) calls
/// [`Exit::keep_focus_out`].
#[derive(Clone, Default)]
pub struct Exit {
    phase: Rc<Cell<ExitPhase>>,
    /// What had focus outside the overlay while it faded.
    outside: Rc<RefCell<Option<gpui::FocusHandle>>>,
}

impl std::fmt::Debug for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Exit").field(&self.phase.get()).finish()
    }
}

/// `handle` as drawn on a control: while `leaving`, out of the Tab order
/// (same focus id, so nothing else about the control changes).
#[must_use]
pub fn tab_stop_unless(handle: &gpui::FocusHandle, leaving: bool) -> gpui::FocusHandle {
    let handle = handle.clone();
    if leaving {
        handle.tab_stop(false)
    } else {
        handle
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum ExitPhase {
    #[default]
    Open,
    Leaving(std::time::Instant),
    Gone,
}

impl Exit {
    fn start(&self, cx: &App) {
        if self.phase.get() == ExitPhase::Open {
            self.phase.set(if cx.reduce_motion() {
                ExitPhase::Gone
            } else {
                ExitPhase::Leaving(cx.background_executor().now())
            });
        }
    }

    /// Finished leaving: draw nothing.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.phase.get() == ExitPhase::Gone
    }

    /// `handle` for one of the overlay's own controls: once it is leaving,
    /// out of the Tab order.
    #[must_use]
    pub fn handle(&self, handle: &gpui::FocusHandle) -> gpui::FocusHandle {
        tab_stop_unless(handle, self.phase.get() != ExitPhase::Open)
    }

    /// For an overlay whose controls are not its own (`inside` holds them):
    /// if Tab reaches it while it fades, it is gone at once and focus goes
    /// back to where it was.
    pub fn keep_focus_out(&self, inside: &gpui::FocusHandle, window: &mut Window, cx: &mut App) {
        if !matches!(self.phase.get(), ExitPhase::Leaving(_)) {
            return;
        }
        if inside.contains_focused(window, cx) {
            self.phase.set(ExitPhase::Gone);
            if let Some(back) = self.outside.borrow_mut().take() {
                window.focus(&back, cx);
            }
        } else {
            *self.outside.borrow_mut() = window.focused(cx);
        }
    }

    /// How far through leaving (0.0 to 1.0, eased), or `None` while open.
    /// Asks for frames while it fades; at the end it is gone.
    pub fn progress(
        &self,
        duration: std::time::Duration,
        window: &mut Window,
        cx: &App,
    ) -> Option<f32> {
        match self.phase.get() {
            ExitPhase::Open => None,
            ExitPhase::Gone => Some(1.0),
            ExitPhase::Leaving(since) => {
                let elapsed = cx
                    .background_executor()
                    .now()
                    .saturating_duration_since(since);
                let t = elapsed.as_secs_f32() / duration.as_secs_f32().max(f32::EPSILON);
                if t >= 1.0 {
                    self.phase.set(ExitPhase::Gone);
                    Some(1.0)
                } else {
                    window.request_animation_frame();
                    Some(crate::motion::EASE_EXIT.at(t))
                }
            }
        }
    }

    /// Laid over a leaving overlay's panel: the pointer can't press
    /// anything in it while it fades. Give the panel `relative()`.
    #[must_use]
    pub fn cover() -> gpui::Div {
        div().absolute().top_0().left_0().size_full().occlude()
    }
}

/// An overlay a [`Slot`] can hold: it fades out through its [`Exit`].
pub trait Exits {
    fn exit(&self) -> &Exit;
}

use gpui::prelude::*;

/// An open overlay in its slot.
struct Open<T> {
    view: Entity<T>,
    kind: Kind,
    z: usize,
    _subscriptions: Vec<Subscription>,
}

/// Where a view keeps one overlay: open or closed, what to refocus when it
/// closes, and where it stacks. Render it as the view's last child.
pub struct Slot<T> {
    open: Option<Open<T>>,
    /// The overlay that just closed, fading out (see [`Exit`]).
    leaving: Option<(Open<T>, Exit)>,
    focus_return: FocusReturn,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            open: None,
            leaving: None,
            focus_return: FocusReturn::default(),
        }
    }
}

impl<T: Render + EventEmitter<DismissEvent> + Exits> Slot<T> {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    #[must_use]
    pub fn view(&self) -> Option<&Entity<T>> {
        self.open.as_ref().map(|o| &o.view)
    }

    /// Opens the overlay `build` makes (closing any open one first). What
    /// has focus now gets it back on close; `build` moves focus inside.
    /// `slot` finds this slot in the owning view `V`. Returns the overlay,
    /// to subscribe to its other events (see [`Slot::keep`]).
    pub fn open<V: 'static>(
        &mut self,
        kind: Kind,
        slot: fn(&mut V) -> &mut Slot<T>,
        build: impl FnOnce(&mut Window, &mut Context<T>) -> T,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Entity<T> {
        // Anything still fading goes now.
        self.leaving = None;
        if self.open.is_some() {
            self.open = None;
        } else {
            self.focus_return.capture(window, cx);
        }
        let view = cx.new(|cx| build(window, cx));
        let closed = cx.subscribe_in(
            &view,
            window,
            move |owner, _, _: &DismissEvent, window, cx| {
                slot(owner).close(window, cx);
                cx.notify();
            },
        );
        self.open = Some(Open {
            view: view.clone(),
            kind,
            z: next_z(cx),
            _subscriptions: vec![closed],
        });
        cx.notify();
        view
    }

    /// Keeps `subscription` (to the open overlay) until it closes.
    pub fn keep(&mut self, subscription: Subscription) {
        if let Some(open) = self.open.as_mut() {
            open._subscriptions.push(subscription);
        }
    }

    /// Closes the overlay; focus goes back to what had it before. It fades
    /// out over a moment, taking no input.
    pub fn close(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(mut open) = self.open.take() {
            self.focus_return.restore(window, cx);
            open._subscriptions.clear();
            let exit = open.view.read(cx).exit().clone();
            exit.start(cx);
            open.view.update(cx, |_, cx| cx.notify());
            self.leaving = (!exit.is_gone()).then_some((open, exit));
        }
    }

    /// The overlay at its place in the stack, when open.
    #[must_use]
    pub fn render(&self) -> Option<AnyElement> {
        let open = match (&self.open, &self.leaving) {
            (Some(open), _) => open,
            (None, Some((leaving, exit))) if !exit.is_gone() => leaving,
            _ => return None,
        };
        Some(
            deferred(open.view.clone())
                .with_priority(priority(open.kind, open.z))
                .into_any_element(),
        )
    }
}

/// A dimmed backdrop over the content behind something that covers it (a
/// sidebar or panel sliding over a narrow window); it fades in, and a
/// click on it (`on_click`) dismisses what it sits under. Not a control:
/// no hover, no Tab stop (Esc dismisses from the keyboard).
pub fn scrim(id: impl Into<gpui::ElementId>, theme: &crate::Theme) -> gpui::Stateful<gpui::Div> {
    use gpui::{InteractiveElement as _, Styled as _};
    gpui::div().id(id).bg(theme.colors.scrim)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::{ContextMenu, MenuItem};
    use gpui::{TestAppContext, VisualTestContext, size};

    /// A window that only shows one menu.
    #[derive(Default)]
    struct Host {
        menu: Slot<ContextMenu>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().children(self.menu.render())
        }
    }

    fn open_below(
        host: &Entity<Host>,
        trigger: Bounds<Pixels>,
        cx: &mut VisualTestContext,
    ) -> Bounds<Pixels> {
        host.update_in(cx, |h, window, cx| {
            h.menu.close(window, cx);
            h.menu.open(
                Kind::Menu,
                |h: &mut Host| &mut h.menu,
                move |window, cx| {
                    let items = ["One", "Two", "Three", "Four"]
                        .map(|l| MenuItem::new(l, l))
                        .to_vec();
                    ContextMenu::below("Menu", items, trigger, window, cx)
                },
                window,
                cx,
            );
        });
        cx.run_until_parked();
        // Past the enter animation.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(500));
        cx.run_until_parked();
        cx.debug_bounds("context-menu").expect("menu drawn")
    }

    #[gpui::test]
    fn overlays_flip_at_the_window_edges_and_stay_inside(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (host, cx) = cx.add_window_view(|_, _| Host::default());
        cx.simulate_resize(size(px(600.0), px(400.0)));
        let button = |x: f32, y: f32| Bounds::new(point(px(x), px(y)), size(px(120.0), px(32.0)));

        let below = open_below(&host, button(100.0, 40.0), cx);
        assert!(below.top() >= px(72.0), "below its button: {below:?}");

        let above = open_below(&host, button(100.0, 340.0), cx);
        assert!(
            above.bottom() <= px(340.0),
            "flipped above at the bottom: {above:?}"
        );

        let right = open_below(&host, button(560.0, 40.0), cx);
        assert!(
            right.right() <= px(600.0 - space::S2) + px(0.5),
            "8 px inside the right edge: {right:?}"
        );
    }

    #[test]
    fn later_overlays_stack_higher_and_toasts_and_tooltips_stay_on_top() {
        let menu = priority(Kind::Menu, 7);
        let dialog = priority(Kind::Dialog, 3);
        let menu_from_dialog = priority(Kind::Menu, 4);
        assert!(
            menu_from_dialog > dialog,
            "a menu opened from a dialog is over it"
        );
        assert!(priority(Kind::Toast, 0) > menu);
        assert!(priority(Kind::Tooltip, 0) > priority(Kind::Toast, 0));
        assert!(Kind::Dialog.is_modal() && Kind::Sheet.is_modal());
        assert!(!Kind::Popover.is_modal() && !Kind::Menu.is_modal());
        assert!(!Kind::Toast.takes_focus() && !Kind::Tooltip.takes_focus());
        assert_eq!(Kind::Sheet.elevation(), Elevation::Modal);
        assert_eq!(Kind::Popover.elevation(), Elevation::Overlay);
    }
}
