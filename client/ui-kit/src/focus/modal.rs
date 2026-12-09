//! Focus in and out of overlays (docs/04 §11.2, *Overlays*): an overlay gives focus back to
//! what had it when it closes; a modal keeps Tab, Shift-Tab and F6 inside itself; a non-modal
//! overlay closes when Tab, Shift-Tab or F6 leave it.

use std::rc::Rc;

use gpui::{App, FocusHandle, InteractiveElement, WeakFocusHandle, Window};

use crate::shortcuts::actions::{FocusNext, FocusPrev, NextRegion, PrevRegion};

/// Remembers what had focus before an overlay opened, to give it back on close.
#[derive(Debug, Default)]
pub struct FocusReturn(Option<WeakFocusHandle>);

impl FocusReturn {
    /// Remembers what has focus now (call as the overlay opens, before it takes focus).
    pub fn capture(&mut self, window: &Window, cx: &App) {
        self.0 = window.focused(cx).map(|h| h.downgrade());
    }

    /// Whether something is remembered.
    #[must_use]
    pub const fn is_captured(&self) -> bool {
        self.0.is_some()
    }

    /// Focuses what was captured, once. Returns `false` if it no longer exists, wasn't drawn
    /// in the last frame (a row scrolled out of a virtual list) or nothing was captured: the
    /// caller then picks a sensible place, never nowhere (§11.2, *Lost focus*).
    pub fn restore(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.restore_to(window, cx).is_some()
    }

    /// [`Self::restore`], returning what got focus.
    pub fn restore_to(&mut self, window: &mut Window, cx: &mut App) -> Option<FocusHandle> {
        let handle = self
            .0
            .take()
            .and_then(|h| h.upgrade())
            .filter(|h| h.is_rendered(window))?;
        window.focus(&handle, cx);
        Some(handle)
    }

    /// Forgets what was captured: focus went somewhere else on purpose.
    pub fn forget(&mut self) {
        self.0 = None;
    }
}

/// Runs when focus leaves a non-modal overlay by the keyboard ([`leave_keys`]).
pub type OnLeave = Rc<dyn Fn(&mut Window, &mut App)>;

/// Makes `element` a non-modal overlay's container (a menu, a popover): it tracks
/// `container`; Tab and Shift-Tab move inside it, and past either end focus comes back to the
/// container and `on_leave` runs (it closes the overlay, whose owner gives focus back to its
/// trigger). F6 and Shift-F6 run `on_leave` and carry on to the window's panes in the same
/// keypress (only modals trap, §11.2): the overlay closes by an event, so its owner gives focus
/// back once this handler is done, and the pane move goes out from there, right after.
#[must_use]
pub fn leave_keys<E: InteractiveElement>(
    element: E,
    container: &FocusHandle,
    on_leave: &OnLeave,
) -> E {
    let tab = |forward: bool| {
        let (on_leave, container) = (Rc::clone(on_leave), container.clone());
        move |window: &mut Window, cx: &mut App| {
            if forward {
                window.focus_next(cx);
            } else {
                window.focus_prev(cx);
            }
            if !container.contains_focused(window, cx) {
                window.focus(&container, cx);
                on_leave(window, cx);
            }
        }
    };
    let region = |forward: bool| {
        let (on_leave, container) = (Rc::clone(on_leave), container.clone());
        move |window: &mut Window, cx: &mut App| {
            on_leave(window, cx);
            let (handle, container) = (window.window_handle(), container.clone());
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        // Still inside (nothing gave focus back): stop, or it would come
                        // straight back here.
                        let Some(focused) = window
                            .focused(cx)
                            .filter(|_| !container.contains_focused(window, cx))
                        else {
                            return;
                        };
                        if forward {
                            focused.dispatch_action(&NextRegion, window, cx);
                        } else {
                            focused.dispatch_action(&PrevRegion, window, cx);
                        }
                    })
                    .ok();
            });
        }
    };
    let (next, prev, f6, shift_f6) = (tab(true), tab(false), region(true), region(false));
    element
        .track_focus(container)
        .on_action(move |_: &FocusNext, window, cx| next(window, cx))
        .on_action(move |_: &FocusPrev, window, cx| prev(window, cx))
        .on_action(move |_: &NextRegion, window, cx| f6(window, cx))
        .on_action(move |_: &PrevRegion, window, cx| shift_f6(window, cx))
}

/// Makes `element` a modal's container: it tracks `container`, Tab and Shift-Tab wrap inside
/// it, and F6 stays put (only modals trap; §11.2). The window's own Tab handling
/// ([`super::window_keys`]) sits further out, so this one wins while focus is inside.
#[must_use]
pub fn modal_keys<E: InteractiveElement>(element: E, container: &FocusHandle) -> E {
    let (next, prev) = (container.clone(), container.clone());
    element
        .track_focus(container)
        .on_action(move |_: &FocusNext, window, cx| trap_next(&next, window, cx))
        .on_action(move |_: &FocusPrev, window, cx| trap_prev(&prev, window, cx))
        .on_action(|_: &NextRegion, _, _| {})
        .on_action(|_: &PrevRegion, _, _| {})
}

/// Tab inside a modal: the next Tab stop in `container`, wrapping to its first.
pub fn trap_next(container: &FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus_next(cx);
    if !container.contains_focused(window, cx) {
        window.focus(container, cx);
        window.focus_next(cx);
        if !container.contains_focused(window, cx) {
            window.focus(container, cx);
        }
    }
}

/// The most Tab stops [`trap_prev`] walks to find a modal's last one.
const MAX_STOPS: usize = 512;

/// Shift-Tab inside a modal: the previous Tab stop in `container`, wrapping to its last.
pub fn trap_prev(container: &FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus_prev(cx);
    if container.contains_focused(window, cx) && !container.is_focused(window) {
        return;
    }
    // GPUI's Tab order isn't readable from outside, so walk forward from the container to
    // find its last Tab stop.
    window.focus(container, cx);
    let mut last = None;
    for _ in 0..MAX_STOPS {
        window.focus_next(cx);
        let focused = window.focused(cx);
        if !container.contains_focused(window, cx) || focused == last {
            break;
        }
        last = focused;
    }
    window.focus(last.as_ref().unwrap_or(container), cx);
}
