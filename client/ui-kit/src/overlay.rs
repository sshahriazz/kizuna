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

use std::cell::Cell;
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

/// While an overlay is open nothing else scrolls. Paint this (anywhere)
/// with it: every scroll is stopped while capturing, before any other view
/// sees it, whatever the hit test or listener order, and a scroll over one
/// of `panels` scrolls that panel here instead. Later panels are on top.
pub fn lock_scroll(panels: Vec<ScrollHandle>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                cx.stop_propagation();
                let Some(s) = panels
                    .iter()
                    .rev()
                    .find(|s| s.bounds().contains(&e.position))
                else {
                    return;
                };
                let dy = e.delta.pixel_delta(window.line_height()).y;
                let mut offset = s.offset();
                let y = (offset.y + dy).min(px(0.0)).max(-s.max_offset().y);
                if y != offset.y {
                    offset.y = y;
                    s.set_offset(offset);
                    window.refresh();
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
pub fn layer(
    kind: Kind,
    panels: Vec<ScrollHandle>,
    on_outside: OnOutside,
    theme: &Theme,
    window: &Window,
    content: AnyElement,
) -> impl IntoElement + use<> {
    let viewport = window.viewport_size();
    anchored().position(point(px(0.0), px(0.0))).child(
        div()
            .id("overlay-layer")
            .w(viewport.width)
            .h(viewport.height)
            .occlude()
            .when(kind.is_modal(), |d| d.bg(theme.colors.scrim))
            .child(lock_scroll(panels))
            .on_any_mouse_down(move |_, window, cx| {
                cx.stop_propagation();
                on_outside(window, cx);
            })
            .child(content),
    )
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
    focus_return: FocusReturn,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            open: None,
            focus_return: FocusReturn::default(),
        }
    }
}

impl<T: Render + EventEmitter<DismissEvent>> Slot<T> {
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

    /// Closes the overlay; focus goes back to what had it before.
    pub fn close(&mut self, window: &mut Window, cx: &mut App) {
        if self.open.take().is_some() {
            self.focus_return.restore(window, cx);
        }
    }

    /// The overlay at its place in the stack, when open.
    #[must_use]
    pub fn render(&self) -> Option<AnyElement> {
        let open = self.open.as_ref()?;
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
