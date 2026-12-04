//! Orderly shutdown (docs/02 §14): one stop signal for the node, then each
//! subsystem stops in reverse start order, within its grace period. A
//! subsystem that overruns its grace is left behind (logged) so the rest
//! still stop; the kernel's root stops last and takes any such task with it.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::watch;

type StopFn = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

struct StopStep {
    name: &'static str,
    grace: Duration,
    stop: StopFn,
}

/// How a subsystem's stop went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    InTime,
    /// It overran its grace period.
    Overran,
}

/// The node's shutdown. Cheap to clone.
#[derive(Clone)]
pub struct Shutdown {
    signal: watch::Sender<bool>,
    steps: Arc<Mutex<Vec<StopStep>>>,
}

/// Resolves once the node starts shutting down.
pub struct Stopping(watch::Receiver<bool>);

impl Stopping {
    pub async fn wait(mut self) {
        let _ = self.0.wait_for(|stopping| *stopping).await;
    }
}

impl Default for Shutdown {
    fn default() -> Self {
        Self::new()
    }
}

impl Shutdown {
    #[must_use]
    pub fn new() -> Self {
        Self {
            signal: watch::Sender::new(false),
            steps: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Resolves when shutdown begins (the HTTP server drains on it).
    #[must_use]
    pub fn stopping(&self) -> Stopping {
        Stopping(self.signal.subscribe())
    }

    /// Whether shutdown has begun (`/readyz` turns false).
    #[must_use]
    pub fn is_stopping(&self) -> bool {
        *self.signal.borrow()
    }

    /// Registers how subsystem `name` stops; call it as the subsystem
    /// starts, so the stop order is the reverse of the start order.
    pub fn on_stop<F, Fut>(&self, name: &'static str, grace: Duration, stop: F)
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.steps
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(StopStep {
                name,
                grace,
                stop: Box::new(move || Box::pin(stop())),
            });
    }

    /// Signals shutdown, then stops every subsystem, last started first.
    /// Returns each subsystem's outcome, in stop order.
    pub async fn run(&self) -> Vec<(&'static str, Stopped)> {
        self.signal.send_replace(true);
        let steps = std::mem::take(&mut *self.steps.lock().unwrap_or_else(PoisonError::into_inner));
        let mut outcomes = Vec::with_capacity(steps.len());
        for step in steps.into_iter().rev() {
            let outcome = match tokio::time::timeout(step.grace, (step.stop)()).await {
                Ok(()) => {
                    tracing::info!(subsystem = step.name, "stopped");
                    Stopped::InTime
                }
                Err(_) => {
                    tracing::warn!(
                        subsystem = step.name,
                        grace_ms = u64::try_from(step.grace.as_millis()).unwrap_or(u64::MAX),
                        "did not stop within its grace period; moving on"
                    );
                    Stopped::Overran
                }
            };
            outcomes.push((step.name, outcome));
        }
        outcomes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn stops_in_reverse_start_order_within_grace() {
        let shutdown = Shutdown::new();
        let order = Arc::new(Mutex::new(Vec::new()));
        for name in ["telemetry", "dependencies", "background", "gateway"] {
            let order = Arc::clone(&order);
            shutdown.on_stop(name, Duration::from_secs(1), move || async move {
                order.lock().unwrap().push(name);
            });
        }
        // One that never finishes.
        shutdown.on_stop("stuck", Duration::from_millis(500), std::future::pending);
        let stopping = shutdown.stopping();
        let outcomes = shutdown.run().await;
        stopping.wait().await;
        assert!(shutdown.is_stopping());
        assert_eq!(
            outcomes,
            [
                ("stuck", Stopped::Overran),
                ("gateway", Stopped::InTime),
                ("background", Stopped::InTime),
                ("dependencies", Stopped::InTime),
                ("telemetry", Stopped::InTime),
            ]
        );
        assert_eq!(
            *order.lock().unwrap(),
            ["gateway", "background", "dependencies", "telemetry"]
        );
    }
}
