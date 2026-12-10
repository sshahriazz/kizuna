//! The wait before a skeleton or a spinner shows (docs/04 §9.8 *Skeleton*, *Spinner*): only
//! once loading has taken longer than `delay-pending`, so a fast load goes straight to its
//! content and never flashes them. When the wait began is kept beside the component, keyed by
//! its id, for as long as it is drawn; one timer ([`Wake`]) redraws it when the delay is over.
//! (A busy button keeps its own wait the same way, `button::pending`.)

use std::time::Instant;

use gpui::{App, ElementId, Window};

use super::child_id;
use crate::ActiveTheme as _;
use crate::motion::Wake;

/// When the wait began, and its one pending redraw.
#[derive(Default)]
struct Since {
    since: Option<Instant>,
    wake: Wake,
}

/// Whether the component `id` shows now: from `delay-pending` after it was first drawn (at once
/// with motion zeroed). A component no longer drawn forgets when it began, so the next load
/// waits afresh.
pub(super) fn due(id: &ElementId, window: &mut Window, cx: &mut App) -> bool {
    let state = window.use_keyed_state(child_id(id, "pending"), cx, |_, _| Since::default());
    let now = cx.background_executor().now();
    let delay = cx.theme().motion.delay.pending;
    let since = state.update(cx, |s, _| *s.since.get_or_insert(now));
    let due = since.checked_add(delay).unwrap_or(since);
    if now >= due {
        return true;
    }
    let wake = state.read(cx).wake.clone();
    wake.at(due, window, cx);
    false
}
