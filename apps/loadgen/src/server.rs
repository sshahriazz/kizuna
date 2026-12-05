//! The server's memory and CPU while the load runs, sampled every second
//! on a thread of its own: from its `/diagz` (the server's own process
//! sampler: resident memory, and percent of one core), or, given
//! `--server-pid`, read here from the operating system (`/proc` on Linux;
//! a containerised server's host PID works too).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use kizuna_contract_health::Diagnostics;
use serde::Serialize;

const EVERY: Duration = Duration::from_secs(1);

/// Where samples come from.
#[derive(Debug, Clone)]
pub enum Source {
    /// `GET <server>/diagz`.
    Diagz(String),
    /// This process id, through the operating system.
    Pid(u32),
}

/// One reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// Since the run started.
    pub at: Duration,
    pub rss_bytes: Option<u64>,
    /// Percent of one core over the last interval (may exceed 100).
    pub cpu_percent: Option<f32>,
}

/// Samples until dropped.
pub struct Sampler {
    samples: Arc<Mutex<Vec<Sample>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Sampler {
    /// Starts sampling `source`; times are measured from `start`.
    #[must_use]
    pub fn start(source: Source, start: Instant) -> Self {
        let samples = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (samples, stop) = (samples.clone(), stop.clone());
            std::thread::Builder::new()
                .name("server-sampler".into())
                .spawn(move || run(&source, start, &samples, &stop))
                .ok()
        };
        Self {
            samples,
            stop,
            thread,
        }
    }

    /// The samples so far.
    #[must_use]
    pub fn samples(&self) -> Vec<Sample> {
        self.samples
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(source: &Source, start: Instant, samples: &Mutex<Vec<Sample>>, stop: &AtomicBool) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .build()
        .into();
    let mut system = sysinfo::System::new().ok();
    let mut next = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let (rss_bytes, cpu_percent) = match source {
            Source::Diagz(server) => agent
                .get(format!("{}/diagz", server.trim_end_matches('/')))
                .call()
                .ok()
                .and_then(|mut r| r.body_mut().read_json::<Diagnostics>().ok())
                .map_or((None, None), |d| {
                    (d.process.rss_bytes, d.process.cpu_percent)
                }),
            Source::Pid(pid) => system.as_mut().map_or((None, None), |system| {
                let pid = sysinfo::Pid::from_u32(*pid);
                system.refresh_processes_specifics(
                    sysinfo::ProcessesToUpdate::Some(&[pid]),
                    true,
                    sysinfo::ProcessRefreshKind::nothing()
                        .with_cpu()
                        .with_memory(),
                );
                system
                    .process(pid)
                    .map_or((None, None), |p| (Some(p.memory()), Some(p.cpu_usage())))
            }),
        };
        samples
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Sample {
                at: start.elapsed(),
                rss_bytes,
                cpu_percent,
            });
        next += EVERY;
        // Short sleeps, so dropping the sampler doesn't wait a whole second.
        while Instant::now() < next && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// The samples taken within `[from, to)`.
fn within(samples: &[Sample], from: Duration, to: Duration) -> impl Iterator<Item = &Sample> {
    samples.iter().filter(move |s| s.at >= from && s.at < to)
}

/// The median resident memory within a window.
#[must_use]
pub fn median_rss(samples: &[Sample], from: Duration, to: Duration) -> Option<u64> {
    let mut v: Vec<u64> = within(samples, from, to)
        .filter_map(|s| s.rss_bytes)
        .collect();
    v.sort_unstable();
    v.get(v.len() / 2).copied()
}

/// The highest resident memory within a window.
#[must_use]
pub fn peak_rss(samples: &[Sample], from: Duration, to: Duration) -> Option<u64> {
    within(samples, from, to).filter_map(|s| s.rss_bytes).max()
}

/// CPU within a window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Cpu {
    /// Mean percent of one core.
    pub mean_percent: f32,
    pub max_percent: f32,
    pub samples: usize,
}

/// CPU over a window; `None` without samples.
#[must_use]
#[allow(clippy::cast_precision_loss)] // a few thousand samples at most
pub fn cpu(samples: &[Sample], from: Duration, to: Duration) -> Option<Cpu> {
    let v: Vec<f32> = within(samples, from, to)
        .filter_map(|s| s.cpu_percent)
        .collect();
    if v.is_empty() {
        return None;
    }
    Some(Cpu {
        mean_percent: v.iter().sum::<f32>() / v.len() as f32,
        max_percent: v.iter().copied().fold(0.0, f32::max),
        samples: v.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(at: u64, rss: u64, cpu: f32) -> Sample {
        Sample {
            at: Duration::from_secs(at),
            rss_bytes: Some(rss),
            cpu_percent: Some(cpu),
        }
    }

    #[test]
    fn windows_give_medians_peaks_and_cpu() {
        let v = [
            s(0, 10, 1.0),
            s(1, 30, 2.0),
            s(2, 20, 3.0),
            s(3, 100, 50.0),
            s(4, 90, 70.0),
        ];
        let secs = Duration::from_secs;
        assert_eq!(median_rss(&v, secs(0), secs(3)), Some(20));
        assert_eq!(peak_rss(&v, secs(0), secs(10)), Some(100));
        let c = cpu(&v, secs(3), secs(5)).unwrap();
        assert!((c.mean_percent - 60.0).abs() < f32::EPSILON);
        assert!((c.max_percent - 70.0).abs() < f32::EPSILON);
        assert_eq!(cpu(&v, secs(9), secs(10)), None);
        assert_eq!(median_rss(&v, secs(9), secs(10)), None);
    }
}
