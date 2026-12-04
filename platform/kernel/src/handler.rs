//! Request handlers: a panic fails one request, and slow ones are recorded.
//!
//! [`run`] wraps a handler (a command from a session, an HTTP request) in
//! `catch_unwind`: a panic becomes [`Panicked`] (the caller answers
//! `INTERNAL`), and the session, the process and every other task carry on.
//!
//! It also times the handler (the watchdog, docs/02 §4): over 10 ms counts
//! as slow (`kizuna.handler.slow`, level `warn`), over 250 ms also logs a
//! slow-handler event with its trace. **It never restarts anything**: on one
//! shared vCPU slowness comes from load, and restarts would add to it.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::time::Duration;

use futures_util::FutureExt as _;
use tokio::time::Instant;

use crate::metrics;

/// Over this, a handler counts as slow (a warning metric).
pub const SLOW: Duration = Duration::from_millis(10);
/// Over this, a slow-handler event is logged with its trace.
pub const VERY_SLOW: Duration = Duration::from_millis(250);

/// The handler panicked; its message, for the log (never for the client).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panicked(pub String);

impl std::fmt::Display for Panicked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "handler panicked: {}", self.0)
    }
}

impl std::error::Error for Panicked {}

/// How slow a handler was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Ok,
    Slow,
    VerySlow,
}

/// How `elapsed` counts.
#[must_use]
pub fn speed(elapsed: Duration) -> Speed {
    if elapsed > VERY_SLOW {
        Speed::VerySlow
    } else if elapsed > SLOW {
        Speed::Slow
    } else {
        Speed::Ok
    }
}

/// Runs handler `name`, isolating a panic and timing it. `name` is a metric
/// attribute: a name from code or a route template, never ids or user data.
///
/// # Errors
/// [`Panicked`] if the handler panicked.
pub async fn run<T>(name: &str, handler: impl Future<Output = T>) -> Result<T, Panicked> {
    let start = Instant::now();
    let result = AssertUnwindSafe(handler).catch_unwind().await;
    let elapsed = start.elapsed();
    metrics::handler_ran(name, elapsed, speed(elapsed));
    if speed(elapsed) == Speed::VerySlow {
        tracing::warn!(
            handler = name,
            elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            "slow handler"
        );
    }
    result.map_err(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".to_owned());
        metrics::handler_panicked(name);
        tracing::error!(handler = name, panic = %message, "handler panicked; the request failed");
        Panicked(message)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_panic_fails_one_call_and_the_next_one_works() {
        let r = run("test.panics", async {
            if true {
                panic!("boom");
            }
            1
        })
        .await;
        assert_eq!(r, Err(Panicked("boom".into())));
        assert_eq!(run("test.panics", async { 2 }).await, Ok(2));
    }

    #[test]
    fn the_watchdog_grades_by_time() {
        assert_eq!(speed(Duration::from_millis(3)), Speed::Ok);
        assert_eq!(speed(Duration::from_millis(11)), Speed::Slow);
        assert_eq!(speed(Duration::from_millis(251)), Speed::VerySlow);
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_handler_still_finishes() {
        let r = run("test.slow", async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            "done"
        })
        .await;
        assert_eq!(r, Ok("done"));
    }
}
