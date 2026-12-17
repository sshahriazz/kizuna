//! The launch screen (docs/04 §9.5 *Launch screen*; ported from v1's slice 1.12): what the
//! main window shows while the app gets ready, so nobody looks at a blank or frozen window.
//!
//! - **Says what it is doing:** "Restoring your session…", "Connecting to the server…",
//!   "Loading your workspaces…", in `small` `text-muted` beside a `loader` that shows only after
//!   `delay-pending` (the kit's spinner), so a quick launch says nothing.
//! - **Never stuck:** after [`SLOW_LAUNCH`](crate::timing::SLOW_LAUNCH), "Taking longer than
//!   usual." with Try again (secondary, `refresh`) and Work offline (ghost: into the app now, on
//!   what this device saved; the connection keeps trying).
//! - **Not waited on when there is no need:** signed in with their last state kept on this
//!   device (O5), the app goes straight in after Restoring, connection or not.
//! - v2 drops v1's breathing mark: the mark fades in once and stays still (§7.3 row 69).
//!
//! This module is the plain model (the steps, what each took, whether it is slow), testable
//! without a window; [`view`] draws it; the window runs the steps
//! ([`crate::app_view::AppView`]).

pub mod view;

use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub use view::{LaunchEvent, LaunchScreen};

/// What the app does before its first screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Who was signed in on this device: the session kept in the OS keychain (live), read
    /// when the session starts.
    Session,
    /// The connection to the server is up, or there is no network (the app opens on what
    /// this device saved).
    Connect,
    /// The person's workspaces arrived (live and signed in).
    Workspaces,
}

impl Step {
    /// What the screen says while this step runs.
    #[must_use]
    pub const fn status(self) -> &'static str {
        match self {
            Self::Session => "Restoring your session…",
            Self::Connect => "Connecting to the server…",
            Self::Workspaces => "Loading your workspaces…",
        }
    }

    /// The step's name in the details.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Session => "Restore your session",
            Self::Connect => "Connect to the server",
            Self::Workspaces => "Load your workspaces",
        }
    }
}

/// A step that started, and how long it took once done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Record {
    step: Step,
    started: Instant,
    took: Option<Duration>,
}

/// The launch so far: its steps, and whether it is taking longer than usual.
#[derive(Debug, Clone, Default)]
pub struct Launch {
    records: Vec<Record>,
    slow: bool,
}

impl Launch {
    /// `step` started at `now` (again, if it ran before).
    pub fn begin(&mut self, step: Step, now: Instant) {
        self.records.retain(|r| r.step != step);
        self.records.push(Record {
            step,
            started: now,
            took: None,
        });
    }

    /// `step` is done at `now`.
    pub fn finish(&mut self, step: Step, now: Instant) {
        if let Some(r) = self.records.iter_mut().find(|r| r.step == step) {
            r.took = Some(now.saturating_duration_since(r.started));
        }
    }

    /// The step running now, if any.
    #[must_use]
    pub fn current(&self) -> Option<Step> {
        self.records
            .iter()
            .rev()
            .find(|r| r.took.is_none())
            .map(|r| r.step)
    }

    /// "Taking longer than usual" is showing.
    #[must_use]
    pub const fn is_slow(&self) -> bool {
        self.slow
    }

    /// The wait ran out: slow, if a step is still running. True if that changed anything.
    pub fn turn_slow(&mut self) -> bool {
        let slow = self.current().is_some();
        let changed = slow && !self.slow;
        self.slow |= slow;
        changed
    }

    /// Try again: the wait for "Taking longer than usual" starts over.
    pub fn retry(&mut self) {
        self.slow = false;
    }

    /// What happened so far, a line per step, as the details list it ("Connect to the
    /// server: waiting, 6.2 s so far").
    #[must_use]
    pub fn details(&self, now: Instant) -> Vec<String> {
        self.records
            .iter()
            .map(|r| {
                let how = match r.took {
                    Some(took) => format!("done in {}", duration_label(took)),
                    None => format!(
                        "waiting, {} so far",
                        duration_label(now.saturating_duration_since(r.started))
                    ),
                };
                format!("{}: {how}", r.step.name())
            })
            .collect()
    }

    /// The log line once the app is ready: how long since the process started, each step.
    #[must_use]
    pub fn summary(&self) -> String {
        let total: Duration = self.records.iter().filter_map(|r| r.took).sum();
        let steps = self
            .records
            .iter()
            .map(|r| {
                format!(
                    "{} {}",
                    r.step.name().to_lowercase(),
                    r.took.map_or_else(|| "skipped".into(), duration_label)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "launch: ready {} after the process started ({steps}; {} of work)",
            duration_label(since_process_start()),
            duration_label(total)
        )
    }
}

/// "3 ms", "1.2 s".
#[must_use]
pub fn duration_label(d: Duration) -> String {
    if d.as_secs() == 0 {
        format!("{} ms", d.as_millis())
    } else {
        format!("{:.1} s", d.as_secs_f32())
    }
}

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// Notes when the process started (first thing in [`crate::run`]), for the log line that
/// says how long the ready app took.
pub fn mark_process_start() {
    let _ = PROCESS_START.set(Instant::now());
}

/// Wall-clock time since the process started (zero if never marked).
fn since_process_start() -> Duration {
    PROCESS_START.get().map_or(Duration::ZERO, Instant::elapsed)
}

#[cfg(test)]
mod tests;
