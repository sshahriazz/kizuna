//! The wall clock the invite dialog reads (how long its link has left, G134), installed by the
//! host; the view models read no clock (ADR 038). A feature never depends on another, so this
//! is the workspaces' own (onboarding, the inbox and the message list keep theirs).

use std::sync::Arc;

use gpui::{App, Global};

/// The wall clock.
#[derive(Clone)]
pub struct Clock {
    wall_ms: Arc<dyn Fn() -> i64 + Send + Sync>,
}

impl Global for Clock {}

impl Clock {
    /// The system's clock.
    #[must_use]
    pub fn system() -> Self {
        Self {
            wall_ms: Arc::new(system_ms),
        }
    }

    /// A clock stopped at `unix_ms` (tests).
    #[must_use]
    pub fn fixed(unix_ms: i64) -> Self {
        Self {
            wall_ms: Arc::new(move || unix_ms),
        }
    }

    /// Now, as ms since the epoch.
    #[must_use]
    pub fn now_ms(&self) -> i64 {
        (self.wall_ms)()
    }

    /// The installed clock (the system's when none is).
    #[must_use]
    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>()
            .cloned()
            .unwrap_or_else(Self::system)
    }
}

/// Installs `clock` for the workspaces.
pub fn set_clock(clock: Clock, cx: &mut App) {
    cx.set_global(clock);
}

/// The system's wall clock, as ms since the epoch.
fn system_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
