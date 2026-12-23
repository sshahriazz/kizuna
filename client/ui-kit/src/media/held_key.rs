//! Whether a key is held down on a previewable card, its repeats still coming. GPUI drops
//! `Window::preview_file` while the event in hand is a repeat (they would reopen a preview just
//! closed) and doesn't say so: a file that arrives then waits here for the key to be let go.
//!
//! Noted at each repeat the card hears; over at a key-up, a new press, a modifier's change, and
//! when the card loses focus or its window is no longer in front (the key-up goes elsewhere
//! then), so it never sticks.

use gpui::{App, FocusHandle, Global, Subscription, WeakFocusHandle, Window};

type Then = Box<dyn FnOnce(&mut App)>;

/// There is one keyboard.
#[derive(Default)]
struct Held(Option<Repeating>);

impl Global for Held {}

struct Repeating {
    focus: WeakFocusHandle,
    waiting: Vec<Then>,
    _lost: Subscription,
}

/// Whether a key repeats on the card with `focus`.
pub(super) fn repeats(focus: &FocusHandle, cx: &App) -> bool {
    cx.try_global::<Held>()
        .and_then(|h| h.0.as_ref())
        .is_some_and(|r| r.focus.upgrade().as_ref() == Some(focus))
}

/// The card with `focus` heard a repeat.
pub(super) fn repeated(focus: &FocusHandle, window: &mut Window, cx: &mut App) {
    if repeats(focus, cx) {
        return;
    }
    let_go(cx);
    // Heard as the window leaves the front too.
    let lost = window.on_focus_out(focus, cx, |_, _, cx| let_go(cx));
    cx.default_global::<Held>().0 = Some(Repeating {
        focus: focus.downgrade(),
        waiting: Vec::new(),
        _lost: lost,
    });
}

/// The key is let go: what waited runs, once this event is done.
pub(super) fn let_go(cx: &mut App) {
    if !cx.has_global::<Held>() {
        return;
    }
    if let Some(held) = cx.global_mut::<Held>().0.take() {
        for then in held.waiting {
            cx.defer(then);
        }
    }
}

/// Runs `then` once the key is let go; soon, if none is held.
pub(super) fn when_let_go(then: Then, cx: &mut App) {
    match cx.default_global::<Held>().0.as_mut() {
        Some(held) => held.waiting.push(then),
        None => cx.defer(then),
    }
}
