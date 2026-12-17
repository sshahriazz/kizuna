//! v1's floor: what v1's `bench-list` measured, the numbers v2's list must come in under
//! (docs/CLIENT-WORKLIST.md T3: "under v1's floor"; docs/CLIENT-WORK.md, Baselines).
//!
//! Where they come from: docs/CLIENT-WORK.md's Baselines table. The row "v1's frame times, the
//! floor v2 must beat" holds the GPUI 0.3.15 run (P2, 2026-12-08, commit c531bfa); the row "GPUI
//! version" holds the 0.3.16 run (P3, 2026-12-08, commit fc2b231). Both were measured with v1's
//! bench (`client/ui-gallery/benches/virtual_list.rs` at the `ui-v1` tag) on the owner's Mac,
//! over the script this bench repeats frame for frame. The bench judges against the 0.3.16 run,
//! the GPUI v2 runs on (the stricter of the two); the 0.3.15 run is printed beside it.
//!
//! The numbers are the frame's work on the UI thread (input, layout, text shaping, paint), in
//! ms, over v1's judged frames. GPU and copy-back times were reported, not judged (0.3.15:
//! 6.28 / 9.03 / 37.50).

/// One run's frame work, in ms.
#[derive(Debug, Clone, Copy)]
pub struct Floor {
    /// Which run.
    pub name: &'static str,
    pub median: f64,
    pub p99: f64,
    pub max: f64,
}

/// v1 on GPUI 0.3.16 (P3): the floor the bench judges.
pub const V1_ON_0_3_16: Floor = Floor {
    name: "v1 on GPUI 0.3.16",
    median: 0.71,
    p99: 1.13,
    max: 1.49,
};

/// v1 on GPUI 0.3.15 (P2): printed for reference.
pub const V1_ON_0_3_15: Floor = Floor {
    name: "v1 on GPUI 0.3.15",
    median: 1.07,
    p99: 1.85,
    max: 2.89,
};

/// The measures of a run that are above `floor`, by name ("p99 1.20 > 1.13").
#[must_use]
pub fn above(floor: &Floor, median: f64, p99: f64, max: f64) -> Vec<String> {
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
/// don't compare with the owner's Mac); the frame budget is judged either way. CI (T6) runs
/// with it off and judges only the frame budget; `just bench-list` on the owner's Mac judges
/// both.
#[must_use]
pub fn judged() -> bool {
    std::env::var("KIZUNA_BENCH_FLOOR").as_deref() != Ok("off")
}
