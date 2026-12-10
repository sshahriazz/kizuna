//! What the bench prints, and its verdict: v1's script judged against v1's floor, every frame
//! against the frame budget.

use std::process::ExitCode;
use std::time::Duration;

use crate::floor::{self, Floor};

/// Which part of the script a frame belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The first frames (opening the channel): reported, not in v1's judged set.
    Open,
    /// The flick up through history, older pages loading.
    Flick,
    /// Back to the newest.
    Jump,
    /// The trackpad's small steps.
    Read,
    /// Messages arriving at the bottom.
    Arrive,
    /// Not in v1's script: the newest page spliced over the rows on screen.
    Resync,
}

impl Phase {
    /// The frames v1's bench judged (and its floor covers).
    const V1: [Self; 4] = [Self::Flick, Self::Jump, Self::Read, Self::Arrive];

    fn name(self) -> &'static str {
        match self {
            Self::Open => "opening the channel",
            Self::Flick => "flick up, history loading",
            Self::Jump => "jump to the newest",
            Self::Read => "reading (trackpad)",
            Self::Arrive => "arrivals at the bottom",
            Self::Resync => "resync (splice on screen)",
        }
    }
}

/// What one frame cost.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub phase: Phase,
    /// Input, layout, shaping and paint (judged).
    pub work: Duration,
    /// The GPU's picture and the copy back (reported).
    pub gpu: Duration,
    /// Rows wholly on screen after it.
    pub on_screen: usize,
}

#[must_use]
pub fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Median, p99 and max of `values` in ms (v1's percentiles: the value at `(n - 1) × p`).
fn stats(mut values: Vec<Duration>) -> Option<[f64; 3]> {
    if values.is_empty() {
        return None;
    }
    values.sort();
    let pct = |p: f64| ms(values[((values.len() - 1) as f64 * p) as usize]);
    Some([pct(0.5), pct(0.99), pct(1.0)])
}

fn line(stats: Option<[f64; 3]>) -> String {
    stats.map_or_else(
        || "no frames".to_owned(),
        |[median, p99, max]| format!("median {median:.2} ms · p99 {p99:.2} ms · max {max:.2} ms"),
    )
}

fn floor_line(floor: &Floor) -> String {
    format!(
        "median {:.2} ms · p99 {:.2} ms · max {:.2} ms",
        floor.median, floor.p99, floor.max
    )
}

fn pick(frames: &[Frame], phases: &[Phase], f: fn(&Frame) -> Duration) -> Vec<Duration> {
    frames
        .iter()
        .filter(|frame| phases.contains(&frame.phase))
        .map(f)
        .collect()
}

/// Prints the run and judges it.
pub fn print(frames: &[Frame], loaded: usize, budget: Duration) -> ExitCode {
    let most_rows = frames.iter().map(|f| f.on_screen).max().unwrap_or(0);
    println!(
        "virtual list (v2) · 100,000 messages · {loaded} loaded by the end · \
         at most {most_rows} rows on screen"
    );
    println!(
        "opening the channel (not judged against the floor): {}",
        frames
            .iter()
            .filter(|f| f.phase == Phase::Open)
            .map(|f| format!("{:.1} ms", ms(f.work)))
            .collect::<Vec<_>>()
            .join(", ")
    );

    let v1 = pick(frames, &Phase::V1, |f| f.work);
    let count = v1.len();
    let ours = stats(v1);
    println!("v1's script, {count} frames");
    println!("  frame work (judged): {}", line(ours));
    println!(
        "  {} (the floor):  {}",
        floor::V1_ON_0_3_16.name,
        floor_line(&floor::V1_ON_0_3_16)
    );
    println!(
        "  {} (reference):  {}",
        floor::V1_ON_0_3_15.name,
        floor_line(&floor::V1_ON_0_3_15)
    );
    println!(
        "  GPU and copy back:   {}",
        line(stats(pick(frames, &Phase::V1, |f| f.gpu)))
    );
    for phase in Phase::V1.into_iter().chain([Phase::Resync]) {
        let work = pick(frames, &[phase], |f| f.work);
        let judged = if Phase::V1.contains(&phase) {
            ""
        } else {
            " (not v1's: budget only)"
        };
        println!(
            "  {:<28} {:>4} frames · {}{judged}",
            phase.name(),
            work.len(),
            line(stats(work))
        );
    }

    let mut failures = Vec::new();
    let over = frames.iter().filter(|f| f.work > budget).count();
    if over > 0 {
        failures.push(format!(
            "{over} frames over the frame budget ({:.0} ms)",
            ms(budget)
        ));
    }
    let above = ours.map_or_else(Vec::new, |[median, p99, max]| {
        floor::above(&floor::V1_ON_0_3_16, median, p99, max)
    });
    if !above.is_empty() {
        let what = format!("above v1's floor: {}", above.join(", "));
        if floor::judged() {
            failures.push(what);
        } else {
            println!("note (KIZUNA_BENCH_FLOOR=off, not judged): {what}");
        }
    }
    if failures.is_empty() {
        let floor = if above.is_empty() {
            "at or under v1's floor"
        } else {
            "floor not judged"
        };
        println!("ok: {floor}, no frame over {:.0} ms", ms(budget));
        ExitCode::SUCCESS
    } else {
        println!("FAIL: {}", failures.join("; "));
        ExitCode::FAILURE
    }
}
