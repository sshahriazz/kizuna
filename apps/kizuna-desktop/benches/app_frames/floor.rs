//! v1's floor: what v1's `bench-app` measured, the numbers v2's shell must come in under
//! (docs/CLIENT-WORKLIST.md T5: "under v1's floor"; docs/CLIENT-WORK.md, Baselines).
//!
//! Where they come from: docs/CLIENT-WORK.md's Baselines table, v1's own bench
//! (`apps/kizuna-desktop/benches/app_frames.rs` at the `ui-v1` tag) on the owner's Mac. The row
//! "v1's frame times, the floor v2 must beat" is the GPUI 0.3.15 run (P2, 2026-12-08); the row
//! "GPUI version" gives the 0.3.16 run (P3) exactly only where it moved (switching 1.52 / 5.92 /
//! 8.00), the others "within a few tenths of a ms". Each phase is judged against the stricter
//! of the two runs recorded.
//!
//! The numbers are each frame's work on the UI thread (input, layout, text shaping, paint), in
//! ms. v1's typing and history phases have no v2 counterpart yet (no composer, no message list
//! in the shell): they join when those screens land (F-T5).

/// One v1 phase's frame work, in ms.
#[derive(Debug, Clone, Copy)]
pub struct Floor {
    /// v1's phase, and which run.
    pub name: &'static str,
    pub median: f64,
    pub p99: f64,
    pub max: f64,
}

/// v1's typing (0.3.15): one region (the composer) redrawn, every other view cached. The floor
/// for v2's cached frame, a connection update that redraws the status bar alone.
pub const TYPING: Floor = Floor {
    name: "v1's typing, GPUI 0.3.15",
    median: 0.70,
    p99: 1.13,
    max: 3.10,
};

/// v1's pointer moving over the sidebar and the messages (0.3.15).
pub const POINTER: Floor = Floor {
    name: "v1's pointer, GPUI 0.3.15",
    median: 0.46,
    p99: 0.64,
    max: 2.89,
};

/// v1's channel switching (0.3.16, the stricter run).
pub const SWITCHING: Floor = Floor {
    name: "v1's switching, GPUI 0.3.16",
    median: 1.52,
    p99: 5.92,
    max: 8.00,
};

/// v1's sidebar and right panel closing and opening, every frame of the animation (0.3.15).
pub const PANELS: Floor = Floor {
    name: "v1's panels, GPUI 0.3.15",
    median: 1.15,
    p99: 3.37,
    max: 4.70,
};

/// v1's full redraws, every cached view bypassed (0.3.15).
pub const REDRAW: Floor = Floor {
    name: "v1's full redraw, GPUI 0.3.15",
    median: 1.12,
    p99: 1.21,
    max: 1.25,
};

/// The measures of a run that are above `floor`, by name ("p99 1.20 > 1.13").
#[must_use]
pub fn above(floor: &Floor, [median, p99, max]: [f64; 3]) -> Vec<String> {
    [
        ("median", median, floor.median),
        ("p99", p99, floor.p99),
        ("max", max, floor.max),
    ]
    .into_iter()
    .filter(|(_, ours, theirs)| ours > theirs)
    .map(|(name, ours, theirs)| format!("{name} {ours:.2} > {theirs:.2}"))
    .collect()
}

/// `KIZUNA_BENCH_FLOOR=off` reports the floor without judging it (another machine's numbers
/// don't compare with the owner's Mac), as `bench-list` does; the frame budget, the render
/// counts and the cached pictures are judged either way.
#[must_use]
pub fn judged() -> bool {
    std::env::var("KIZUNA_BENCH_FLOOR").as_deref() != Ok("off")
}
