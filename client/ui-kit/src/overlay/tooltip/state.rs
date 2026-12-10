//! One control's tooltip over time, kept beside the control by its id: when the pointer came
//! onto it, whether focus came by the keyboard, whether Esc or a press hid it, and the tooltip
//! view while it shows or fades. The app keeps which one shows (only one at a time) and when
//! the last one went, for the swap.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Context, ElementId, Entity, EntityId, Global, SharedString, Subscription,
    WeakEntity, Window,
};

use super::Tip;
use super::view::Tooltip;
use crate::ActiveTheme as _;
use crate::motion::Wake;
use crate::overlay::TriggerBounds;

/// The tooltip showing in the app, and the last one to hide (it may still be fading) and when.
#[derive(Default)]
struct Tooltips {
    shown: Option<WeakEntity<TipState>>,
    fading: Option<WeakEntity<TipState>>,
    hidden_at: Option<Instant>,
}

impl Global for Tooltips {}

impl Tooltips {
    /// Whether another control's tooltip than `me`'s is showing.
    fn other_showing(&self, me: EntityId, cx: &App) -> bool {
        self.shown
            .as_ref()
            .filter(|s| s.entity_id() != me)
            .and_then(WeakEntity::upgrade)
            .is_some_and(|s| s.read(cx).is_showing(cx))
    }

    /// Whether the last tooltip hid no more than `swap` (`delay-tooltip-swap`) before `now`.
    fn hid_within(&self, now: Instant, swap: Duration) -> bool {
        self.hidden_at
            .is_some_and(|at| now <= at.checked_add(swap).unwrap_or(at))
    }
}

/// One control's tooltip.
pub(super) struct TipState {
    /// When the pointer's tooltip is due, while the pointer is on the control.
    due: Option<Instant>,
    /// The control has focus, and it came by the keyboard: shown at once.
    keyboard: bool,
    /// The control had focus when last drawn.
    focused: bool,
    /// Esc, a press, or another tooltip hid it: hidden until the pointer and focus have both
    /// left the control.
    hushed: bool,
    /// The label is cut short (a truncated label's tooltip shows only then).
    cut: Rc<Cell<bool>>,
    bounds: TriggerBounds,
    view: Option<Entity<Tooltip>>,
    wake: Wake,
    /// Esc, heard before anything else while it shows.
    escape: Option<Subscription>,
}

/// The tooltip state of the control `id`, kept while the control is drawn.
pub(super) fn of(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<TipState> {
    let key = ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static("tooltip"));
    window.use_keyed_state(key, cx, |_, _| TipState {
        due: None,
        keyboard: false,
        focused: false,
        hushed: false,
        cut: Rc::new(Cell::new(false)),
        bounds: TriggerBounds::new(),
        view: None,
        wake: Wake::new(),
        escape: None,
    })
}

impl TipState {
    pub(super) fn cut(&self) -> Rc<Cell<bool>> {
        Rc::clone(&self.cut)
    }

    pub(super) const fn bounds(&self) -> &TriggerBounds {
        &self.bounds
    }

    /// Showing, not fading out.
    fn is_showing(&self, cx: &App) -> bool {
        self.view
            .as_ref()
            .is_some_and(|v| v.read(cx).shown().is_open())
    }

    /// The pointer came onto the control (`on`) or left it. Its tooltip is due after
    /// `delay-tooltip`, or at once when it swaps with a neighbour's.
    pub(super) fn hover(&mut self, on: bool, cx: &mut Context<Self>) {
        self.due = if on {
            let now = cx.background_executor().now();
            let (delay, swap) = {
                let d = &cx.theme().motion.delay;
                (d.tooltip, d.tooltip_swap)
            };
            let me = cx.entity_id();
            let swaps = self.is_showing(cx)
                || cx
                    .try_global::<Tooltips>()
                    .is_some_and(|t| t.other_showing(me, cx) || t.hid_within(now, swap));
            let wait = if swaps { Duration::ZERO } else { delay };
            Some(now.checked_add(wait).unwrap_or(now))
        } else {
            None
        };
        cx.notify();
    }

    /// Esc or a press on the control: hidden until the pointer and focus have both left.
    pub(super) fn hush(&mut self, cx: &mut Context<Self>) {
        if !self.hushed {
            self.hushed = true;
            cx.notify();
        }
    }
}

/// Shows or hides `state`'s tooltip for this render of its control, and returns the view to
/// draw (showing or fading). `focused`: the control has focus; `say`: there is something to
/// say (a truncated label: it is cut short).
pub(super) fn sync(
    state: &Entity<TipState>,
    focused: bool,
    say: bool,
    tip: Tip,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<Tooltip>> {
    let now = cx.background_executor().now();
    let by_keyboard = window.last_input_was_keyboard();
    let (show, wait) = state.update(cx, |s, _| {
        if focused != s.focused {
            s.focused = focused;
            s.keyboard = focused && by_keyboard;
        }
        if !focused && s.due.is_none() {
            s.hushed = false;
        }
        let pointer = s.due.is_some_and(|due| due <= now);
        let show = say && !s.hushed && (s.keyboard || pointer);
        let wait = s.due.filter(|due| *due > now && say && !s.hushed);
        (show, wait)
    });
    if let Some(due) = wait {
        let wake = state.read(cx).wake.clone();
        wake.at(due, window, cx);
    }
    if show {
        appear(state, tip, window, cx);
    } else {
        hide(state, now, cx);
    }
    let view = state.read(cx).view.clone();
    match view {
        Some(view) if view.read(cx).shown().is_gone() => {
            state.update(cx, |s, _| s.view = None);
            None
        }
        view => view,
    }
}

/// Shows the tooltip (or keeps it showing, saying `tip`), hiding any other at once: the one
/// showing, and the one still fading out (a swap leaves one tooltip, not two).
fn appear(state: &Entity<TipState>, tip: Tip, window: &mut Window, cx: &mut App) {
    if state.read(cx).is_showing(cx) {
        let view = state.read(cx).view.clone();
        if let Some(view) = view {
            view.update(cx, |v, cx| v.say(tip, cx));
        }
        return;
    }
    let me = state.downgrade();
    let (previous, fading) = {
        let tooltips = cx.default_global::<Tooltips>();
        (tooltips.shown.replace(me.clone()), tooltips.fading.take())
    };
    if let Some(previous) = previous.and_then(|p| p.upgrade())
        && previous != *state
    {
        previous.update(cx, |s, cx| {
            s.hushed = true;
            s.escape = None;
            cx.notify();
        });
        gone_now(&previous, cx);
    }
    if let Some(fading) = fading.and_then(|f| f.upgrade())
        && fading != *state
    {
        gone_now(&fading, cx);
    }
    let bounds = state.read(cx).bounds.clone();
    let view = cx.new(|cx| Tooltip::new(tip, bounds, cx));
    let handle = window.window_handle();
    let escape = cx.intercept_keystrokes(move |event, window, cx| {
        let key = &event.keystroke;
        if window.window_handle() != handle || key.key != "escape" || key.modifiers.modified() {
            return;
        }
        let Some(state) = me.upgrade() else {
            return;
        };
        // The first Esc hides the tooltip and stops there (WCAG 1.4.13: dismissible without
        // moving the pointer or focus); the next does what Esc does there.
        if state.read(cx).is_showing(cx) {
            state.update(cx, |s, cx| s.hush(cx));
            cx.stop_propagation();
        }
    });
    state.update(cx, |s, _| {
        s.view = Some(view);
        s.escape = Some(escape);
    });
}

/// Fades the tooltip out, if it shows.
fn hide(state: &Entity<TipState>, now: Instant, cx: &mut App) {
    if !state.read(cx).is_showing(cx) {
        return;
    }
    let me = state.entity_id();
    state.update(cx, |s, cx| {
        s.escape = None;
        if let Some(view) = &s.view {
            view.read(cx).shown().close();
            view.update(cx, |_, cx| cx.notify());
        }
    });
    let tooltips = cx.default_global::<Tooltips>();
    tooltips.hidden_at = Some(now);
    tooltips.fading = Some(state.downgrade());
    if tooltips.shown.as_ref().is_some_and(|s| s.entity_id() == me) {
        tooltips.shown = None;
    }
}

/// `state`'s tooltip, showing or fading, gone at once.
fn gone_now(state: &Entity<TipState>, cx: &mut App) {
    let view = state.read(cx).view.clone();
    if let Some(view) = view {
        view.read(cx).shown().close_now();
        view.update(cx, |_, cx| cx.notify());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tooltip_swaps_in_only_within_the_swap_delay_of_the_last() {
        let t0 = Instant::now();
        let ms = Duration::from_millis(1);
        let tooltips = Tooltips {
            shown: None,
            fading: None,
            hidden_at: Some(t0),
        };
        assert!(tooltips.hid_within(t0 + ms * 100, ms * 300));
        assert!(!tooltips.hid_within(t0 + ms * 400, ms * 300));
        assert!(
            !Tooltips::default().hid_within(t0, ms * 300),
            "none hid yet"
        );
    }
}
