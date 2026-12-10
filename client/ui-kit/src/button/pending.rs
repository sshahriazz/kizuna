//! A busy control's wait for its spinner (docs/04 §9.1 *Loading*, §10.2): the label hides at
//! once (its width kept), and `loader` shows only after `delay-pending`, so a quick action
//! never flashes it. When the control turned busy is kept beside it, keyed by its id, for as
//! long as it stays busy; one timer ([`Wake`]) redraws it when the delay is over.

use std::sync::Arc;
use std::time::Instant;

use gpui::{App, ElementId, SharedString, Window};

use crate::ActiveTheme as _;
use crate::motion::Wake;

/// When the control turned busy, and its one pending redraw.
#[derive(Default)]
struct Since {
    since: Option<Instant>,
    wake: Wake,
}

/// Whether the busy control `id` shows its spinner now: from `delay-pending` after it turned
/// busy (at once with motion zeroed). Call it only while the control is busy: one drawn idle
/// forgets when it began, so the next wait starts afresh.
pub(super) fn spinner_due(id: &ElementId, window: &mut Window, cx: &mut App) -> bool {
    let key = ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static("pending"));
    let state = window.use_keyed_state(key, cx, |_, _| Since::default());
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    #[test]
    fn the_wait_is_the_pending_delay_and_zeroed_motion_waits_for_nothing() {
        use crate::Theme;
        use crate::tokens::{Density, Identity, Variant};
        for identity in Identity::ALL {
            let theme = Theme::new(identity, Variant::Light, Density::Comfortable, 1.0);
            assert!(theme.motion.delay.pending > Duration::ZERO, "{identity:?}");
            assert_eq!(theme.motion.zeroed().delay.pending, Duration::ZERO);
        }
    }
}
