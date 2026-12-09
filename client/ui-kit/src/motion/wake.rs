//! A timer that redraws the current view later: the reduced tint's hold, a capped frame rate.
//! At most one is pending per owner, and a sampler asks again on every render until it reaches
//! its time, so a timer that fires early only costs one more render (docs/04 §7.2.5).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Window};

/// One caller-owned pending wake. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct Wake {
    pending: Rc<Cell<Option<Instant>>>,
}

impl Wake {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The time a wake is pending for, if one is.
    #[must_use]
    pub fn pending(&self) -> Option<Instant> {
        self.pending.get()
    }

    /// Whether a wake for `at` should be set: none is pending, or the pending one is later.
    #[must_use]
    pub fn needed(&self, at: Instant) -> bool {
        self.pending.get().is_none_or(|pending| pending > at)
    }

    /// Redraws the current view at `at`, unless a wake at or before it is pending. The view
    /// samples again then and, if it hasn't reached its time, asks for another.
    pub fn at(&self, at: Instant, window: &Window, cx: &App) {
        if !self.needed(at) {
            return;
        }
        self.pending.set(Some(at));
        let pending = Rc::clone(&self.pending);
        let view = window.current_view();
        let after = at.saturating_duration_since(cx.background_executor().now());
        window
            .spawn(cx, async move |cx| {
                cx.background_executor().timer(after).await;
                if pending.get() == Some(at) {
                    pending.set(None);
                }
                cx.update(move |_, cx| cx.notify(view)).ok();
            })
            .detach();
    }

    /// Forgets the pending wake (its timer still fires once; the view then finds nothing to do).
    pub fn clear(&self) {
        self.pending.set(None);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn one_wake_at_a_time_and_an_earlier_one_wins() {
        let t0 = Instant::now();
        let ms = Duration::from_millis(1);
        let wake = Wake::new();
        assert!(wake.needed(t0 + ms * 10));
        wake.pending.set(Some(t0 + ms * 10));
        assert!(!wake.needed(t0 + ms * 10), "already pending");
        assert!(!wake.needed(t0 + ms * 20), "a later one waits for it");
        assert!(wake.needed(t0 + ms * 5), "an earlier one is set");
        wake.clear();
        assert!(wake.needed(t0 + ms * 10), "fired (early or not): ask again");
    }
}
