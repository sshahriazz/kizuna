//! What the bench prints, and its verdict: each phase against its v1 floor and every frame
//! against the frame budget; the render counts each phase must show; the cached pictures against
//! full redraws; then the binding comparison (reported; its isolation judged).

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::Duration;

use crate::binding::{self, Binding, Run};
use crate::drive::{Frame, Stale};
use crate::floor::{self, Floor};

/// One phase of the script, run.
pub struct Phase {
    pub name: &'static str,
    pub floor: &'static Floor,
    pub frames: Vec<Frame>,
    /// The regions redrawn over the phase, each with how often.
    pub redrawn: BTreeMap<&'static str, u64>,
    /// The frame drawn again after the phase until it settles, then against a full redraw.
    pub stale: Stale,
    /// GPUI's profiler's lines (the `profiler` feature).
    pub profile: Vec<String>,
    /// What the phase had to show and didn't (the connection: the status bar alone).
    pub problems: Vec<String>,
}

#[must_use]
pub fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Median, p99 and max of `values` in ms (v1's percentiles: the value at `(n - 1) × p`).
#[must_use]
pub fn stats(mut values: Vec<Duration>) -> Option<[f64; 3]> {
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
        |[median, p99, max]| format!("median {median:.2} · p99 {p99:.2} · max {max:.2} ms"),
    )
}

/// "status-bar ×200, rail ×1", or "nothing".
fn counts(redrawn: &BTreeMap<&'static str, u64>) -> String {
    if redrawn.is_empty() {
        return "nothing".to_owned();
    }
    redrawn
        .iter()
        .map(|(view, n)| format!("{view} ×{n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Prints the run and judges it.
pub fn print(
    phases: &[Phase],
    at_rest: &BTreeMap<&'static str, u64>,
    runs: &[Run],
    budget: Duration,
) -> ExitCode {
    let mut failures = Vec::new();
    println!("app frames (v2): the shell at 1200 × 760, frame work on the UI thread");
    if at_rest.is_empty() {
        println!("at rest before measuring: nothing redrew over idle frames");
    } else {
        failures.push(format!(
            "not at rest: {} redrew while idle",
            counts(at_rest)
        ));
    }
    for phase in phases {
        judge(phase, budget, &mut failures);
    }
    comparison(runs, &mut failures);

    if failures.is_empty() {
        let verdict = if floor::judged() {
            "at or under v1's floor"
        } else {
            "floor not judged (KIZUNA_BENCH_FLOOR=off)"
        };
        println!(
            "ok: {verdict}, no frame over {:.0} ms, cached views match full redraws, \
             redraws as expected",
            ms(budget)
        );
        ExitCode::SUCCESS
    } else {
        println!("FAIL: {}", failures.join("; "));
        ExitCode::FAILURE
    }
}

fn judge(phase: &Phase, budget: Duration, failures: &mut Vec<String>) {
    let work: Vec<Duration> = phase.frames.iter().map(|f| f.work).collect();
    let ours = stats(work.clone());
    println!(
        "{:<22} {:>4} frames · {}",
        phase.name,
        work.len(),
        line(ours)
    );
    let v1 = phase.floor;
    println!(
        "  {} (the floor): {}",
        v1.name,
        line(Some([v1.median, v1.p99, v1.max]))
    );
    println!(
        "  GPU and copy back (reported): {}",
        line(stats(phase.frames.iter().map(|f| f.gpu).collect()))
    );
    println!("  redrew: {}", counts(&phase.redrawn));
    for profiled in &phase.profile {
        println!("  {profiled}");
    }

    let over = work.iter().filter(|w| **w > budget).count();
    if over > 0 {
        failures.push(format!(
            "{}: {over} frames over the frame budget ({:.0} ms)",
            phase.name,
            ms(budget)
        ));
    }
    let above = ours.map_or_else(Vec::new, |ours| floor::above(v1, ours));
    if !above.is_empty() {
        let what = format!("{}: above v1's floor: {}", phase.name, above.join(", "));
        if floor::judged() {
            failures.push(what);
        } else {
            println!("  note (KIZUNA_BENCH_FLOOR=off, not judged): {what}");
        }
    }
    if phase.stale.draws > 2 {
        println!(
            "  note: {} settled after {} cached draws with nothing new",
            phase.name, phase.stale.draws
        );
    }
    if !phase.stale.settled {
        failures.push(format!(
            "{}: still changing after {} cached draws with nothing new",
            phase.name,
            crate::drive::SETTLE_DRAWS
        ));
    }
    if phase.stale.stale > 0 {
        failures.push(format!(
            "{}: {} pixels differ from a full redraw (a cached view drawn from old state)",
            phase.name, phase.stale.stale
        ));
    }
    failures.extend(
        phase
            .problems
            .iter()
            .map(|p| format!("{}: {p}", phase.name)),
    );
}

/// The binding comparison's table; a run that redrew more than the round trip's view fails.
fn comparison(runs: &[Run], failures: &mut Vec<String>) {
    println!(
        "binding (C16, ADR 038): the round trip moved {} times in a window of n cached views, \
         each on its own topic; ms, median / p99",
        binding::UPDATES
    );
    println!(
        "  {:>5}  {:<26} {:>15} {:>15} {:>13}",
        "views", "binding", "update", "frame", "woken/update"
    );
    for run in runs {
        let update = stats(run.update.clone()).unwrap_or_default();
        let frame = stats(run.frame.clone()).unwrap_or_default();
        println!(
            "  {:>5}  {:<26} {:>7.3} / {:<5.3} {:>7.3} / {:<5.3} {:>13.1}",
            run.n,
            run.binding.name(),
            update[0],
            update[1],
            frame[0],
            frame[1],
            run.woken as f64 / binding::UPDATES as f64
        );
        let expected = BTreeMap::from([(binding::SHOWS_RTT, binding::UPDATES as u64)]);
        if run.redrawn != expected {
            failures.push(format!(
                "binding ({}, {} views): redrew {}, not the round trip's view alone",
                run.binding.name(),
                run.n,
                counts(&run.redrawn)
            ));
        }
    }
    for n in binding::SIZES {
        let median = |binding: Binding| {
            runs.iter()
                .find(|r| r.n == n && r.binding == binding)
                .and_then(|r| stats(r.update.clone()))
                .map(|[median, _, _]| median)
        };
        if let (Some(watch), Some(filtered)) = (median(Binding::Watch), median(Binding::Filtered))
            && watch > 0.0
        {
            println!(
                "  {n} views: events filtered by topic take {:.1}× the update of one entity per topic",
                filtered / watch
            );
        }
    }
}
