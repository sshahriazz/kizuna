//! Circuit breakers: a dependency that fails stops being called for a
//! while, so callers fail fast (`UNAVAILABLE`) instead of piling up behind
//! timeouts, and nothing restarts (ADR 030).
//!
//! **Closed** (calls go through) → after `failures_to_open` failures in a
//! row (errors or timeouts) → **open** (calls fail at once) → after
//! `open_for` → **half-open** (one trial call; the others still fail fast)
//! → the trial succeeds: closed; fails: open again.

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::metrics;
use crate::tree::{BreakerInfo, Tree};

/// A breaker's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakerState {
    Closed,
    Open,
    HalfOpen,
}

impl BreakerState {
    /// For the metric: 0 closed, 1 half-open, 2 open.
    #[must_use]
    pub fn level(self) -> i64 {
        match self {
            Self::Closed => 0,
            Self::HalfOpen => 1,
            Self::Open => 2,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Open => "open",
            Self::HalfOpen => "half-open",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreakerConfig {
    /// Failures in a row that open it.
    pub failures_to_open: u32,
    /// How long it stays open before a trial call.
    pub open_for: Duration,
    /// How long one call may take; longer counts as a failure.
    pub call_timeout: Duration,
}

impl Default for BreakerConfig {
    fn default() -> Self {
        Self {
            failures_to_open: 3,
            open_for: Duration::from_secs(1),
            call_timeout: Duration::from_secs(2),
        }
    }
}

/// Why a call through the breaker failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BreakerError<E> {
    /// Not called: the dependency is failing (`UNAVAILABLE`).
    Open { retry_in: Duration },
    /// It took longer than the call timeout.
    Timeout(Duration),
    /// It answered with an error.
    Failed(E),
}

impl<E: std::fmt::Display> std::fmt::Display for BreakerError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open { retry_in } => write!(
                f,
                "unavailable: circuit breaker open (next try in {} ms)",
                retry_in.as_millis()
            ),
            Self::Timeout(t) => write!(f, "timed out after {} ms", t.as_millis()),
            Self::Failed(e) => e.fmt(f),
        }
    }
}

#[derive(Debug)]
struct State {
    state: BreakerState,
    failures: u32,
    opened_at: Option<Instant>,
    /// Half-open: the one trial call is out.
    trial_out: bool,
    opened: u64,
}

/// One dependency's breaker. Cheap to clone; clones share the state.
#[derive(Clone)]
pub struct Breaker {
    name: &'static str,
    config: BreakerConfig,
    state: Arc<Mutex<State>>,
}

impl Breaker {
    pub(crate) fn new(name: &'static str, config: BreakerConfig, tree: &Tree) -> Self {
        let breaker = Self {
            name,
            config,
            state: Arc::new(Mutex::new(State {
                state: BreakerState::Closed,
                failures: 0,
                opened_at: None,
                trial_out: false,
                opened: 0,
            })),
        };
        let weak = Arc::downgrade(&breaker.state);
        let config = breaker.config;
        tree.breaker(move || {
            let state = weak.upgrade()?;
            let s = state.lock().unwrap_or_else(PoisonError::into_inner);
            Some(BreakerInfo {
                name: name.to_owned(),
                state: s.state,
                consecutive_failures: s.failures,
                opened: s.opened,
                retry_in_ms: (s.state == BreakerState::Open).then(|| {
                    let at = s
                        .opened_at
                        .map_or_else(Instant::now, |t| t + config.open_for);
                    u64::try_from(at.saturating_duration_since(Instant::now()).as_millis())
                        .unwrap_or(u64::MAX)
                }),
            })
        });
        breaker
    }

    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The state now (an open breaker past its wait reads half-open).
    #[must_use]
    pub fn state(&self) -> BreakerState {
        let s = self.lock();
        match (s.state, s.opened_at) {
            (BreakerState::Open, Some(at)) if at.elapsed() >= self.config.open_for => {
                BreakerState::HalfOpen
            }
            (state, _) => state,
        }
    }

    fn transition(&self, s: &mut State, to: BreakerState) {
        if s.state == to {
            return;
        }
        let from = s.state;
        s.state = to;
        match to {
            BreakerState::Open => {
                s.opened_at = Some(Instant::now());
                s.opened += 1;
                tracing::warn!(
                    dependency = self.name,
                    failures = s.failures,
                    "circuit breaker open: calls fail fast for {} ms",
                    self.config.open_for.as_millis()
                );
            }
            BreakerState::Closed => {
                s.failures = 0;
                s.opened_at = None;
                tracing::info!(dependency = self.name, "circuit breaker closed");
            }
            BreakerState::HalfOpen => {}
        }
        metrics::breaker_transition(self.name, from, to);
    }

    /// Whether a call may go out now; `Err` with the wait if not.
    fn admit(&self) -> Result<(), Duration> {
        let mut s = self.lock();
        match s.state {
            BreakerState::Closed => Ok(()),
            BreakerState::Open => {
                let at = s.opened_at.unwrap_or_else(Instant::now);
                let wait = (at + self.config.open_for).saturating_duration_since(Instant::now());
                if wait.is_zero() {
                    self.transition(&mut s, BreakerState::HalfOpen);
                    s.trial_out = true;
                    Ok(())
                } else {
                    Err(wait)
                }
            }
            BreakerState::HalfOpen if s.trial_out => Err(self.config.open_for),
            BreakerState::HalfOpen => {
                s.trial_out = true;
                Ok(())
            }
        }
    }

    fn record(&self, ok: bool) {
        let mut s = self.lock();
        s.trial_out = false;
        if ok {
            s.failures = 0;
            self.transition(&mut s, BreakerState::Closed);
        } else {
            s.failures = s.failures.saturating_add(1);
            let open =
                s.state == BreakerState::HalfOpen || s.failures >= self.config.failures_to_open;
            if open {
                // Reopening restarts the wait.
                if s.state == BreakerState::Open {
                    s.opened_at = Some(Instant::now());
                }
                self.transition(&mut s, BreakerState::Open);
            }
        }
    }

    /// Calls the dependency through the breaker: fails fast while open,
    /// bounded by the call timeout always.
    ///
    /// # Errors
    /// [`BreakerError::Open`] without calling; [`BreakerError::Timeout`] or
    /// [`BreakerError::Failed`] from the call.
    pub async fn call<T, E, F>(&self, call: F) -> Result<T, BreakerError<E>>
    where
        F: Future<Output = Result<T, E>>,
    {
        if let Err(retry_in) = self.admit() {
            return Err(BreakerError::Open { retry_in });
        }
        // If the caller gives up (drops this future), the call neither
        // succeeded nor failed: it is not counted, but a half-open trial is
        // released so the next call can be the trial.
        let mut out = InFlight {
            breaker: self,
            done: false,
        };
        let result = match tokio::time::timeout(self.config.call_timeout, call).await {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(e)) => Err(BreakerError::Failed(e)),
            Err(_) => Err(BreakerError::Timeout(self.config.call_timeout)),
        };
        out.done = true;
        self.record(result.is_ok());
        result
    }

    fn release(&self) {
        self.lock().trial_out = false;
    }
}

/// A call that went out; releases the half-open trial if it is dropped.
struct InFlight<'a> {
    breaker: &'a Breaker,
    done: bool,
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.breaker.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn breaker() -> (Breaker, Tree) {
        let tree = Tree::new();
        let b = Breaker::new(
            "postgres",
            BreakerConfig {
                failures_to_open: 3,
                open_for: Duration::from_secs(1),
                call_timeout: Duration::from_millis(100),
            },
            &tree,
        );
        (b, tree)
    }

    async fn fail(b: &Breaker) -> BreakerError<&'static str> {
        b.call(async { Err::<(), _>("refused") }).await.unwrap_err()
    }

    async fn ok(b: &Breaker) -> Result<u8, BreakerError<&'static str>> {
        b.call(async { Ok(7) }).await
    }

    #[tokio::test(start_paused = true)]
    async fn opens_after_failures_in_a_row_then_fails_fast() {
        let (b, tree) = breaker();
        assert_eq!(fail(&b).await, BreakerError::Failed("refused"));
        assert_eq!(fail(&b).await, BreakerError::Failed("refused"));
        assert_eq!(b.state(), BreakerState::Closed);
        assert_eq!(fail(&b).await, BreakerError::Failed("refused"));
        assert_eq!(b.state(), BreakerState::Open);
        // Fails at once, without calling.
        let called = std::sync::atomic::AtomicBool::new(false);
        let r = b
            .call(async {
                called.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok::<_, &str>(())
            })
            .await;
        assert!(matches!(r, Err(BreakerError::Open { .. })));
        assert!(!called.load(std::sync::atomic::Ordering::SeqCst));
        let info = &tree.snapshot().breakers[0];
        assert_eq!((info.state, info.opened), (BreakerState::Open, 1));
        assert!(info.retry_in_ms.is_some_and(|ms| ms <= 1_000));
    }

    #[tokio::test(start_paused = true)]
    async fn a_success_resets_the_count() {
        let (b, _) = breaker();
        fail(&b).await;
        fail(&b).await;
        assert_eq!(ok(&b).await, Ok(7));
        fail(&b).await;
        fail(&b).await;
        assert_eq!(b.state(), BreakerState::Closed);
    }

    #[tokio::test(start_paused = true)]
    async fn a_trial_after_the_wait_closes_it_or_reopens_it() {
        let (b, _) = breaker();
        for _ in 0..3 {
            fail(&b).await;
        }
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(b.state(), BreakerState::HalfOpen);
        // The trial fails: open again, for another full wait.
        assert_eq!(fail(&b).await, BreakerError::Failed("refused"));
        assert_eq!(b.state(), BreakerState::Open);
        assert!(matches!(ok(&b).await, Err(BreakerError::Open { .. })));
        tokio::time::advance(Duration::from_secs(1)).await;
        // The trial succeeds: closed.
        assert_eq!(ok(&b).await, Ok(7));
        assert_eq!(b.state(), BreakerState::Closed);
    }

    #[tokio::test(start_paused = true)]
    async fn only_one_trial_goes_out_while_half_open() {
        let (b, _) = breaker();
        for _ in 0..3 {
            fail(&b).await;
        }
        tokio::time::advance(Duration::from_secs(1)).await;
        let slow_trial = b.call(async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok::<_, &str>(1)
        });
        let other = async {
            tokio::task::yield_now().await;
            ok(&b).await
        };
        let (trial, other) = tokio::join!(slow_trial, other);
        assert_eq!(trial, Ok(1));
        assert!(matches!(other, Err(BreakerError::Open { .. })));
    }

    #[tokio::test(start_paused = true)]
    async fn a_trial_the_caller_gives_up_on_frees_the_next_trial() {
        let (b, _) = breaker();
        for _ in 0..3 {
            fail(&b).await;
        }
        tokio::time::advance(Duration::from_secs(1)).await;
        // The trial goes out, and its caller stops waiting for it.
        let gave_up = tokio::time::timeout(
            Duration::from_millis(10),
            b.call(std::future::pending::<Result<(), &str>>()),
        )
        .await;
        assert!(gave_up.is_err());
        // Not counted either way; the next call is the trial.
        assert_eq!(b.state(), BreakerState::HalfOpen);
        assert_eq!(ok(&b).await, Ok(7));
        assert_eq!(b.state(), BreakerState::Closed);
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_call_times_out_and_counts_as_a_failure() {
        let (b, _) = breaker();
        for _ in 0..3 {
            let r = b
                .call(async {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    Ok::<_, &str>(())
                })
                .await;
            assert_eq!(r, Err(BreakerError::Timeout(Duration::from_millis(100))));
        }
        assert_eq!(b.state(), BreakerState::Open);
    }
}
