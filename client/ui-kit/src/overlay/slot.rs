//! Where a view keeps one overlay (docs/04 §11.2 *Overlays*): open or closed, where it
//! stacks, focus in when it opens and back to its trigger when it closes. Ported from v1's
//! `Slot`; the overlay's [`Shown`] replaces v1's `Exit`, and a fallback keeps focus from
//! going nowhere when the trigger is gone, or still there but no longer drawn (a row scrolled
//! out of a virtual list). [`dismiss_all`] closes every overlay open in a window, as Esc would
//! (something from outside the window, an invite link, takes the screen).

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, DismissEvent, Entity, EventEmitter,
    FocusHandle, Focusable, Global, IntoElement as _, Render, Subscription, WeakFocusHandle,
    Window, deferred,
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

    /// Whether Esc-like closing may close it now: false while it waits on something it
    /// mustn't drop (a dialog's busy action). True by default.
    fn may_dismiss(&self) -> bool {
        true
    }
}

/// Asks one open overlay to close (emits its `DismissEvent` unless it may not be dismissed
/// now, [`Overlay::may_dismiss`]); false if it is gone.
type Dismiss = Box<dyn Fn(&mut App) -> bool>;

/// The overlays open in the app, with their windows, for [`dismiss_all`].
#[derive(Default)]
struct OpenOverlays(Vec<(AnyWindowHandle, Shown, Dismiss)>);

impl Global for OpenOverlays {}

/// Closes every overlay open in `window` (dialogs, sheets, popovers, menus), each as if Esc
/// closed it, so focus goes back the usual way. For something from outside the window that
/// takes the screen (an invite link opened from a browser): its screen isn't left behind a
/// modal that keeps the keys. A dialog busy with an action stays open, as it does for Esc.
pub fn dismiss_all(window: &Window, cx: &mut App) {
    let here = window.window_handle();
    let mut open = std::mem::take(&mut cx.default_global::<OpenOverlays>().0);
    open.retain(|(_, shown, _)| shown.is_open());
    for (_, _, dismiss) in open.iter().filter(|(w, ..)| *w == here) {
        dismiss(cx);
    }
    // Kept: one that stayed open (busy) is still open the next time; closed ones drop out.
    cx.default_global::<OpenOverlays>().0.extend(open);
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
    /// What the last close gave focus back to, in case it isn't drawn in the next frame.
    returned: Option<WeakFocusHandle>,
    /// Watches for focus lost with nothing drawn to hold it ([`Self::focus_lost`]).
    focus_lost: Option<Subscription>,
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
            returned: None,
            focus_lost: None,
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
        if self.focus_lost.is_none() {
            self.focus_lost = Some(cx.on_focus_lost(window, move |owner, window, cx| {
                slot(owner).focus_lost(window, cx);
            }));
        }
        let view = cx.new(|cx| build(window, cx));
        let shown = view.read(cx).shown().clone();
        shown.set_fallback(&self.fallback);
        if kind.takes_focus() {
            let first = view.read(cx).first_focus(cx);
            window.focus(&first, cx);
        }
        let weak = view.downgrade();
        let overlays = cx.default_global::<OpenOverlays>();
        overlays.0.retain(|(_, shown, _)| shown.is_open());
        overlays.0.push((
            window.window_handle(),
            shown.clone(),
            Box::new(move |cx: &mut App| {
                weak.update(cx, |overlay, cx| {
                    if overlay.may_dismiss() {
                        cx.emit(DismissEvent);
                    }
                })
                .is_ok()
            }),
        ));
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

    /// Closes the overlay, and it fades out over a moment, taking no input. If focus is in it
    /// (or nowhere), focus goes back to what had it before it opened, or to the fallback if
    /// that is gone or not drawn: never nowhere. If something else has focus (a menu item
    /// that moved it on purpose), focus stays there.
    pub fn close(&mut self, window: &mut Window, cx: &mut App) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        open.shown.close();
        open.subscriptions.clear();
        if open.kind.takes_focus() {
            let container = open.view.read(cx).focus_handle(cx);
            let give_back = window
                .focused(cx)
                .is_none_or(|f| !f.is_rendered(window) || container.contains_focused(window, cx));
            if give_back {
                let back = self
                    .focus_return
                    .restore_to(window, cx)
                    .or_else(|| self.fallback.upgrade().inspect(|f| window.focus(f, cx)));
                self.returned = back.map(|h| h.downgrade());
            } else {
                self.focus_return.forget();
            }
        }
        open.view.update(cx, |_, cx| cx.notify());
        self.leaving = Some(open);
    }

    /// Focus was lost with nothing drawn to hold it: if it is what the last close gave focus
    /// back to (a trigger drawn last frame but not this one, as its row scrolled away while
    /// the overlay closed), focus goes to the fallback.
    fn focus_lost(&mut self, window: &mut Window, cx: &mut App) {
        let Some(returned) = self.returned.take().and_then(|h| h.upgrade()) else {
            return;
        };
        if window.focused(cx).as_ref() == Some(&returned)
            && let Some(fallback) = self.fallback.upgrade()
        {
            window.focus(&fallback, cx);
        }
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
