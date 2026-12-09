//! Where a view keeps one overlay (docs/04 §11.2 *Overlays*): open or closed, where it
//! stacks, focus in when it opens and back to its trigger when it closes. Ported from v1's
//! `Slot`; the overlay's [`Shown`] replaces v1's `Exit`, and a fallback keeps focus from
//! going nowhere when the trigger is gone.

use gpui::{
    AnyElement, App, AppContext as _, Context, DismissEvent, Entity, EventEmitter, FocusHandle,
    Focusable, IntoElement as _, Render, Subscription, WeakFocusHandle, Window, deferred,
};

use super::{Kind, Shown, next_z, priority};
use crate::focus::FocusReturn;

/// An overlay a [`Slot`] holds: a view that closes by emitting [`DismissEvent`], whose focus
/// handle its panel tracks ([`super::Layer`]), and whose [`Shown`] it samples each render.
pub trait Overlay: Render + EventEmitter<DismissEvent> + Focusable {
    fn shown(&self) -> &Shown;

    /// Where focus goes as it opens: its first control, or the safe action of a dialog. The
    /// panel itself by default.
    fn first_focus(&self, cx: &App) -> FocusHandle {
        self.focus_handle(cx)
    }
}

/// An overlay in its slot.
struct Open<T> {
    view: Entity<T>,
    kind: Kind,
    z: usize,
    shown: Shown,
    subscriptions: Vec<Subscription>,
}

/// Where a view keeps one overlay. Render [`Slot::render`] as the view's last child.
pub struct Slot<T> {
    open: Option<Open<T>>,
    /// The overlay that just closed, fading out.
    leaving: Option<Open<T>>,
    focus_return: FocusReturn,
    /// Where focus goes if the trigger is gone by the time the overlay closes.
    fallback: WeakFocusHandle,
}

impl<T: Overlay> Slot<T> {
    /// An empty slot. `fallback` gets focus when an overlay closes and its trigger is gone
    /// (the owner's pane or root: something that is drawn and takes keys).
    #[must_use]
    pub fn new(fallback: &FocusHandle) -> Self {
        Self {
            open: None,
            leaving: None,
            focus_return: FocusReturn::default(),
            fallback: fallback.downgrade(),
        }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The open overlay.
    #[must_use]
    pub fn view(&self) -> Option<&Entity<T>> {
        self.open.as_ref().map(|o| &o.view)
    }

    /// Opens the overlay `build` makes, closing any open one first (and dropping one still
    /// fading). What has focus now gets it back on close; focus moves to the overlay's
    /// [`Overlay::first_focus`] if `kind` takes focus. `slot` finds this slot in the owning
    /// view `V`. Returns the overlay, to subscribe to its other events ([`Slot::keep`]).
    pub fn open<V: 'static>(
        &mut self,
        kind: Kind,
        slot: fn(&mut V) -> &mut Self,
        build: impl FnOnce(&mut Window, &mut Context<T>) -> T,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Entity<T> {
        self.leaving = None;
        match self.open.take() {
            // Replaced: focus still goes back to what opened the first.
            Some(open) => open.shown.close_now(),
            None if kind.takes_focus() => self.focus_return.capture(window, cx),
            None => {}
        }
        let view = cx.new(|cx| build(window, cx));
        let shown = view.read(cx).shown().clone();
        if kind.takes_focus() {
            let first = view.read(cx).first_focus(cx);
            window.focus(&first, cx);
        }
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
            shown,
            subscriptions: vec![closed],
        });
        cx.notify();
        view
    }

    /// Keeps `subscription` (to the open overlay) until it closes.
    pub fn keep(&mut self, subscription: Subscription) {
        if let Some(open) = self.open.as_mut() {
            open.subscriptions.push(subscription);
        }
    }

    /// Closes the overlay: focus goes back to what had it before (or to the fallback, never
    /// nowhere), and it fades out over a moment, taking no input.
    pub fn close(&mut self, window: &mut Window, cx: &mut App) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        open.shown.close();
        open.subscriptions.clear();
        if open.kind.takes_focus()
            && !self.focus_return.restore(window, cx)
            && let Some(fallback) = self.fallback.upgrade()
        {
            window.focus(&fallback, cx);
        }
        open.view.update(cx, |_, cx| cx.notify());
        self.leaving = Some(open);
    }

    /// The overlay at its place in the stack, while it is open or fading out.
    pub fn render(&mut self) -> Option<AnyElement> {
        if self.leaving.as_ref().is_some_and(|l| l.shown.is_gone()) {
            self.leaving = None;
        }
        let open = self.open.as_ref().or(self.leaving.as_ref())?;
        Some(
            deferred(open.view.clone())
                .with_priority(priority(open.kind, open.z))
                .into_any_element(),
        )
    }
}
