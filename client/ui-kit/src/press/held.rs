//! Space or Enter held on the focused control (docs/04 §10.2, *Pressed*). GPUI's `active`
//! style follows the mouse only (`div.rs` `compute_style_internal`), and its keyboard click
//! fires on key-up with no look while the key is down. So the kit keeps the one control being
//! pressed by the keyboard (only one element has focus), with GPUI's own cancel rules
//! (`div.rs`, the `pending_keyboard_down` handlers): any other key down cancels, any key up
//! ends it, and so does focus moving away.

use gpui::{App, FocusHandle, Global, KeyDownEvent, Window};

/// The focused control Space or Enter is held on, if any.
#[derive(Default)]
struct Held(Option<FocusHandle>);

impl Global for Held {}

/// Whether Space or Enter is held on `focus`. A held control that no longer has focus is let
/// go of here (focus moved away mid-press), so coming back to it doesn't show it pressed.
pub(super) fn is_held(focus: &FocusHandle, window: &Window, cx: &mut App) -> bool {
    let Some(held) = cx.try_global::<Held>().and_then(|h| h.0.as_ref()) else {
        return false;
    };
    if held != focus {
        return false;
    }
    if focus.is_focused(window) {
        return true;
    }
    cx.set_global(Held(None));
    false
}

/// A key went down while `focus`, or something inside it, had focus.
pub(super) fn key_down(
    focus: &FocusHandle,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    if !focus.is_focused(window) || window.default_prevented() {
        return;
    }
    let stroke = &event.keystroke;
    let activates =
        matches!(stroke.key.as_str(), "enter" | "space") && !stroke.modifiers.modified();
    let ours = cx
        .try_global::<Held>()
        .is_some_and(|h| h.0.as_ref() == Some(focus));
    if activates && !ours {
        cx.set_global(Held(Some(focus.clone())));
        window.refresh();
    } else if !activates && ours {
        let_go(window, cx);
    }
}

/// A key went up: whichever it was, the press is over (GPUI's click, if any, fires on this
/// same key-up).
pub(super) fn key_up(window: &mut Window, cx: &mut App) {
    if cx.try_global::<Held>().is_some_and(|h| h.0.is_some()) {
        let_go(window, cx);
    }
}

fn let_go(window: &mut Window, cx: &mut App) {
    cx.set_global(Held(None));
    // The pressed look was drawn by a full redraw (as a mouse press is); so is its end.
    window.refresh();
}
