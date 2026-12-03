//! Live process statistics (CPU, resident memory), sampled on one small thread.
//!
//! Read by the diagnostics endpoint and exported as OpenTelemetry gauges
//! (`process.cpu.utilization`, `process.memory.usage`).

use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use opentelemetry::metrics::ObservableGauge;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// One sample of this process.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ProcessStats {
    /// CPU used since the previous sample, in percent of ONE core (can exceed 100).
    pub cpu_percent: f32,
    /// Resident set size in bytes.
    pub rss_bytes: u64,
    /// False until the first sample has been taken.
    pub sampled: bool,
}

/// Samples this process on a background thread; cheap to clone.
#[derive(Clone)]
pub struct ProcessSampler {
    latest: Arc<Mutex<ProcessStats>>,
    _gauges: Arc<(ObservableGauge<f64>, ObservableGauge<u64>)>,
}

impl ProcessSampler {
    /// Starts sampling every `interval` (≥ 200 ms gives meaningful CPU numbers).
    /// The thread stops when the last clone is dropped.
    pub fn start(interval: Duration) -> anyhow::Result<Self> {
        let pid = sysinfo::get_current_pid().map_err(|e| anyhow::anyhow!("current pid: {e}"))?;
        let mut system = System::new().map_err(|e| anyhow::anyhow!("sysinfo: {e}"))?;
        let latest = Arc::new(Mutex::new(ProcessStats::default()));
        // The first refresh establishes the CPU baseline.
        sample(&mut system, pid);

        let weak: Weak<Mutex<ProcessStats>> = Arc::downgrade(&latest);
        std::thread::Builder::new()
            .name("kizuna-procstat".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(interval);
                    let Some(latest) = weak.upgrade() else { break };
                    if let Some(stats) = sample(&mut system, pid) {
                        *latest.lock().unwrap_or_else(PoisonError::into_inner) = stats;
                    }
                }
            })?;

        let meter = opentelemetry::global::meter("kizuna");
        let cpu_source = Arc::downgrade(&latest);
        let cpu = meter
            .f64_observable_gauge("process.cpu.utilization")
            .with_unit("1")
            .with_description("CPU used by this process, as a fraction of one core")
            .with_callback(move |observer| {
                if let Some(s) = read(&cpu_source).filter(|s| s.sampled) {
                    observer.observe(f64::from(s.cpu_percent) / 100.0, &[]);
                }
            })
            .build();
        let rss_source = Arc::downgrade(&latest);
        let rss = meter
            .u64_observable_gauge("process.memory.usage")
            .with_unit("By")
            .with_description("Resident set size of this process")
            .with_callback(move |observer| {
                if let Some(s) = read(&rss_source).filter(|s| s.sampled) {
                    observer.observe(s.rss_bytes, &[]);
                }
            })
            .build();

        Ok(Self {
            latest,
            _gauges: Arc::new((cpu, rss)),
        })
    }

    /// The most recent sample.
    #[must_use]
    pub fn latest(&self) -> ProcessStats {
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn read(source: &Weak<Mutex<ProcessStats>>) -> Option<ProcessStats> {
    source
        .upgrade()
        .map(|m| *m.lock().unwrap_or_else(PoisonError::into_inner))
}

fn sample(system: &mut System, pid: Pid) -> Option<ProcessStats> {
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    system.process(pid).map(|p| ProcessStats {
        cpu_percent: p.cpu_usage(),
        rss_bytes: p.memory(),
        sampled: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_this_process() {
        let sampler = ProcessSampler::start(Duration::from_millis(250)).unwrap();
        assert!(!sampler.latest().sampled);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !sampler.latest().sampled {
            assert!(std::time::Instant::now() < deadline, "no sample within 5 s");
            std::thread::sleep(Duration::from_millis(50));
        }
        let stats = sampler.latest();
        assert!(stats.rss_bytes > 1024 * 1024, "RSS looks wrong: {stats:?}");
        assert!(stats.cpu_percent >= 0.0);
    }
}
