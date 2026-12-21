//! Marks that change with time (docs/04 §9.5 "Channel row states", "Workspace rail"): a model
//! built for a minute says when the first timed mute in force ends, and its view wakes then to
//! build it again, so a row or a tile loses its muted look when the mute ends (not at its next
//! redraw).

use std::time::Duration;

use gpui::{Context, Task};
use kizuna_feature_messaging::Clock;

/// A wake at a time (Unix ms), kept while it is the one wanted.
pub(super) type Wake = Option<(i64, Task<()>)>;

/// Keeps `wake` waiting for `ends` (Unix ms; `None`: nothing to wait for): when that time has
/// passed, `then` runs on the view. Cheap when nothing changed: views call it as they draw.
pub(super) fn follow<V: 'static>(
    wake: &mut Wake,
    ends: Option<i64>,
    then: fn(&mut V, &mut Context<V>),
    cx: &mut Context<V>,
) {
    if wake.as_ref().map(|(at, _)| *at) == ends {
        return;
    }
    *wake = ends.map(|at| (at, wake_at(at, then, cx)));
}

fn wake_at<V: 'static>(
    at_ms: i64,
    then: fn(&mut V, &mut Context<V>),
    cx: &mut Context<V>,
) -> Task<()> {
    let wait = at_ms.saturating_sub(Clock::current(cx).now_ms()).max(0);
    let wait = Duration::from_millis(u64::try_from(wait).unwrap_or(0));
    cx.spawn(async move |view, cx| {
        cx.background_executor().timer(wait).await;
        let _ = view.update(cx, then);
    })
}
