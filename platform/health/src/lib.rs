//! Concurrent dependency probes with per-probe timeouts.
//!
//! Generic plumbing: a [`Probe`] knows how to check one dependency; the
//! [`Monitor`] runs all probes concurrently, bounds each by a timeout, and keeps
//! the latest [`ProbeResult`]s for cheap reads (an HTTP `/readyz` handler must
//! never trigger probes itself, or a burst of requests would hammer every
//! dependency).

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use tokio::task::JoinSet;

/// Boxed future returned by [`Probe::check`]: `Ok(detail)` or `Err(reason)`.
pub type CheckFuture<'a> = Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;

/// Checks one dependency.
pub trait Probe: Send + Sync + 'static {
    /// Stable identifier shown to operators, e.g. `"postgres"`.
    fn name(&self) -> &'static str;
    /// Whether the node is unusable without this dependency.
    fn required(&self) -> bool;
    /// Performs one check. `Ok` carries a short detail (e.g. a version).
    fn check(&self) -> CheckFuture<'_>;
}

/// Outcome of one probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ok(String),
    Failing(String),
    /// Not checked yet.
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResult {
    pub name: &'static str,
    pub required: bool,
    pub outcome: Outcome,
    /// Duration of the last completed check.
    pub latency: Option<Duration>,
}

/// Runs probes and remembers the latest results.
#[derive(Clone)]
pub struct Monitor {
    probes: Arc<Vec<Arc<dyn Probe>>>,
    timeout: Duration,
    latest: Arc<RwLock<Vec<ProbeResult>>>,
}

/// Logs only *changes* of a dependency's state, so a steady state is silent.
fn log_transition(before: &ProbeResult, now: &ProbeResult) {
    match (&before.outcome, &now.outcome) {
        (Outcome::Failing(_), Outcome::Ok(detail)) => {
            tracing::info!(dependency = now.name, detail = %detail, "dependency recovered");
        }
        (Outcome::Pending, Outcome::Ok(detail)) => {
            tracing::info!(dependency = now.name, detail = %detail, "dependency ok");
        }
        (Outcome::Ok(_) | Outcome::Pending, Outcome::Failing(reason)) if now.required => {
            tracing::error!(dependency = now.name, reason = %reason, "required dependency failing");
        }
        (Outcome::Ok(_) | Outcome::Pending, Outcome::Failing(reason)) => {
            tracing::warn!(dependency = now.name, reason = %reason, "optional dependency failing");
        }
        _ => {}
    }
}

impl Monitor {
    #[must_use]
    pub fn new(probes: Vec<Arc<dyn Probe>>, timeout: Duration) -> Self {
        let pending = probes
            .iter()
            .map(|p| ProbeResult {
                name: p.name(),
                required: p.required(),
                outcome: Outcome::Pending,
                latency: None,
            })
            .collect();
        Self {
            probes: Arc::new(probes),
            timeout,
            latest: Arc::new(RwLock::new(pending)),
        }
    }

    /// Latest results, in probe registration order. Never blocks on I/O.
    #[must_use]
    pub fn latest(&self) -> Vec<ProbeResult> {
        self.latest.read().map(|r| r.clone()).unwrap_or_default()
    }

    /// Runs every probe once, concurrently, each bounded by the timeout.
    pub async fn run_once(&self) -> Vec<ProbeResult> {
        let mut set = JoinSet::new();
        for (index, probe) in self.probes.iter().enumerate() {
            let probe = Arc::clone(probe);
            let timeout = self.timeout;
            set.spawn(async move {
                let started = Instant::now();
                let outcome = match tokio::time::timeout(timeout, probe.check()).await {
                    Ok(Ok(detail)) => Outcome::Ok(detail),
                    Ok(Err(reason)) => Outcome::Failing(reason),
                    Err(_) => {
                        Outcome::Failing(format!("timed out after {} ms", timeout.as_millis()))
                    }
                };
                let result = ProbeResult {
                    name: probe.name(),
                    required: probe.required(),
                    outcome,
                    latency: Some(started.elapsed()),
                };
                (index, result)
            });
        }

        let mut results: Vec<Option<ProbeResult>> = vec![None; self.probes.len()];
        while let Some(joined) = set.join_next().await {
            // A panicking probe is contained here and reported as failing below.
            if let Ok((index, result)) = joined {
                results[index] = Some(result);
            }
        }
        let results: Vec<ProbeResult> = results
            .into_iter()
            .zip(self.probes.iter())
            .map(|(r, p)| {
                r.unwrap_or_else(|| ProbeResult {
                    name: p.name(),
                    required: p.required(),
                    outcome: Outcome::Failing("probe panicked".into()),
                    latency: None,
                })
            })
            .collect();

        if let Ok(mut latest) = self.latest.write() {
            for (before, now) in latest.iter().zip(&results) {
                log_transition(before, now);
            }
            latest.clone_from(&results);
        }
        results
    }

    /// Re-runs all probes every `interval` until the task is dropped/aborted.
    pub fn spawn_loop(&self, interval: Duration) -> tokio::task::JoinHandle<()> {
        let monitor = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(interval);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                monitor.run_once().await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        name: &'static str,
        required: bool,
        delay: Duration,
        result: Result<&'static str, &'static str>,
    }

    impl Probe for Fake {
        fn name(&self) -> &'static str {
            self.name
        }
        fn required(&self) -> bool {
            self.required
        }
        fn check(&self) -> CheckFuture<'_> {
            Box::pin(async move {
                tokio::time::sleep(self.delay).await;
                self.result.map(str::to_owned).map_err(str::to_owned)
            })
        }
    }

    struct Panics;
    impl Probe for Panics {
        fn name(&self) -> &'static str {
            "panics"
        }
        fn required(&self) -> bool {
            false
        }
        fn check(&self) -> CheckFuture<'_> {
            Box::pin(async { panic!("probe bug") })
        }
    }

    fn fake(
        name: &'static str,
        delay_ms: u64,
        result: Result<&'static str, &'static str>,
    ) -> Arc<dyn Probe> {
        Arc::new(Fake {
            name,
            required: true,
            delay: Duration::from_millis(delay_ms),
            result,
        })
    }

    #[tokio::test(start_paused = true)]
    async fn starts_pending_then_reports_ok_failing_and_timeout_in_order() {
        let m = Monitor::new(
            vec![
                fake("a", 10, Ok("v1")),
                fake("b", 10, Err("down")),
                fake("slow", 5_000, Ok("never")),
            ],
            Duration::from_secs(2),
        );
        assert!(m.latest().iter().all(|r| r.outcome == Outcome::Pending));

        let results = m.run_once().await;
        let names: Vec<_> = results.iter().map(|r| r.name).collect();
        assert_eq!(names, ["a", "b", "slow"]);
        assert_eq!(results[0].outcome, Outcome::Ok("v1".into()));
        assert_eq!(results[1].outcome, Outcome::Failing("down".into()));
        assert_eq!(
            results[2].outcome,
            Outcome::Failing("timed out after 2000 ms".into())
        );
        assert_eq!(m.latest(), results);
    }

    #[tokio::test(start_paused = true)]
    async fn probes_run_concurrently() {
        let m = Monitor::new(
            vec![
                fake("a", 1_000, Ok("x")),
                fake("b", 1_000, Ok("y")),
                fake("c", 1_000, Ok("z")),
            ],
            Duration::from_secs(5),
        );
        let started = tokio::time::Instant::now();
        m.run_once().await;
        assert!(
            started.elapsed() < Duration::from_millis(1_500),
            "probes ran sequentially"
        );
    }

    #[tokio::test]
    async fn a_panicking_probe_is_contained() {
        let m = Monitor::new(
            vec![Arc::new(Panics), fake("ok", 0, Ok("fine"))],
            Duration::from_secs(1),
        );
        let results = m.run_once().await;
        assert_eq!(
            results[0].outcome,
            Outcome::Failing("probe panicked".into())
        );
        assert_eq!(results[1].outcome, Outcome::Ok("fine".into()));
    }
}
