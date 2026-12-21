//! A view's wake at a time on the wall clock (Unix ms): a model built per minute says when its
//! marks next change (a timed mute stops counting at the start of the minute after it ends),
//! and the view wakes then to build it again, so a row or a tile loses its muted look on time,
//! not at its next redraw. One per view; following the same time again costs nothing.

use std::time::Duration;

use gpui::{Context, Task};

/// The time a view waits for, and the timer that wakes it then.
#[derive(Default)]
pub struct WallWake {
    pending: Option<(i64, Task<()>)>,
}

impl WallWake {
    #[must_use]
    pub const fn new() -> Self {
        Self { pending: None }
    }

    /// Keeps waiting for `at` (Unix ms; `None`: nothing to wait for), `now_ms` being the
    /// view's clock now: when that time comes, `then` runs on the view (which calls
    /// [`WallWake::woke`]). Views call it as they draw; the same time again changes nothing.
    pub fn follow<V: 'static>(
        &mut self,
        at: Option<i64>,
        now_ms: i64,
        then: fn(&mut V, &mut Context<V>),
        cx: &mut Context<V>,
    ) {
        if self.pending.as_ref().map(|(pending, _)| *pending) == at {
            return;
        }
        self.pending = at.map(|at| {
            let wait = u64::try_from(at.saturating_sub(now_ms)).unwrap_or(0);
            let task = cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                let _ = view.update(cx, then);
            });
            (at, task)
        });
    }

    /// The time came: the next [`WallWake::follow`] waits again, even for the same time (a
    /// clock a little behind the timer).
    pub fn woke(&mut self) {
        self.pending = None;
    }

    /// The time it waits for, if any.
    #[must_use]
    pub fn pending(&self) -> Option<i64> {
        self.pending.as_ref().map(|(at, _)| *at)
    }
}
