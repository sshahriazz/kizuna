//! Cost classes and the frame budget (docs/04 §7.3 "Cost", §7.4). Each animation names what it
//! re-renders each frame; a window runs at most the budget's number of each class at once, and
//! the next one "starts at its end state". The numbers are the `budget` tokens
//! (`theme.motion.budget`).

use std::time::{Duration, Instant};

use gpui::{App, Global, Window, WindowId};

use crate::theme::ActiveTheme;
use crate::tokens::MotionBudget;

/// What runs each frame while an animation plays, cheapest first (§7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cost {
    /// Nothing: the change happens in one render.
    None,
    /// No render or layout: GPUI moves an SVG sprite in the scene it has (timed transforms).
    Gpu,
    /// A small view (an overlay, the pill, a toast, a burst) and its thin parents.
    Leaf,
    /// The message list's frame, every other visible row reused from its cache.
    Row,
    /// One cached region (the sidebar, the message list, a pane, the rail).
    Region,
    /// A full redraw every frame: never allowed.
    Window,
}

impl Cost {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Gpu,
        Self::Leaf,
        Self::Row,
        Self::Region,
        Self::Window,
    ];

    /// How many may run at once in a window; `None`: any number. A window-wide animation is
    /// never allowed (0).
    #[must_use]
    pub const fn at_once(self, budget: &MotionBudget) -> Option<u32> {
        match self {
            Self::None | Self::Gpu => None,
            Self::Leaf => budget.leaf.at_once,
            Self::Row => budget.row.at_once,
            Self::Region => budget.region.at_once,
            Self::Window => Some(0),
        }
    }

    /// The CPU an animated frame of this class may take (`None` for a window-wide one, which
    /// never runs).
    #[must_use]
    pub const fn cpu(self, budget: &MotionBudget) -> Option<Duration> {
        match self {
            Self::None => Some(Duration::ZERO),
            Self::Gpu => Some(budget.gpu.cpu),
            Self::Leaf => Some(budget.leaf.cpu),
            Self::Row => Some(budget.row.cpu),
            Self::Region => Some(budget.region.cpu),
            Self::Window => None,
        }
    }
}

/// The animations running in each window, by class, each until it ends.
#[derive(Debug)]
pub struct Ledger<K> {
    running: Vec<(K, Cost, Instant)>,
}

impl<K> Default for Ledger<K> {
    fn default() -> Self {
        Self {
            running: Vec::new(),
        }
    }
}

impl Global for Ledger<WindowId> {}

impl<K: Copy + PartialEq> Ledger<K> {
    /// Lets an animation of `cost` in `window` run until `until`, if fewer than `limit` of its
    /// class are running there at `now`; refused, it should draw its end state.
    pub fn admit(
        &mut self,
        window: K,
        cost: Cost,
        now: Instant,
        until: Instant,
        limit: u32,
    ) -> bool {
        self.running.retain(|(_, _, end)| *end > now);
        if self.running(window, cost) >= limit as usize {
            return false;
        }
        self.running.push((window, cost, until));
        true
    }

    /// How many of `cost` are booked in `window` (expired ones count until the next admit).
    #[must_use]
    pub fn running(&self, window: K, cost: Cost) -> usize {
        self.running
            .iter()
            .filter(|(w, c, _)| *w == window && *c == cost)
            .count()
    }
}

/// Books an animation of `cost` in `window` until `until`; `false` means the class is full
/// there and the animation should draw its end state now. Classes with no limit always pass.
pub fn admit(cost: Cost, until: Instant, window: &Window, cx: &mut App) -> bool {
    let Some(limit) = cost.at_once(&cx.theme().motion.budget) else {
        return true;
    };
    let now = cx.background_executor().now();
    let id = window.window_handle().window_id();
    cx.default_global::<Ledger<WindowId>>()
        .admit(id, cost, now, until, limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::BUDGET;

    #[test]
    fn a_ninth_leaf_starts_at_its_end_and_a_slot_frees_when_one_ends() {
        let t0 = Instant::now();
        let ms = Duration::from_millis(1);
        let limit = Cost::Leaf.at_once(&BUDGET).expect("leaves are limited");
        let mut ledger = Ledger::<u8>::default();
        for i in 0..limit {
            assert!(ledger.admit(1, Cost::Leaf, t0, t0 + ms * (100 + i), limit));
        }
        assert!(
            !ledger.admit(1, Cost::Leaf, t0, t0 + ms * 100, limit),
            "the ninth"
        );
        assert!(
            ledger.admit(2, Cost::Leaf, t0, t0 + ms * 100, limit),
            "another window"
        );
        assert!(ledger.admit(1, Cost::Leaf, t0 + ms * 100, t0 + ms * 200, limit));
    }

    #[test]
    fn classes_follow_the_budget() {
        assert_eq!(Cost::Gpu.at_once(&BUDGET), None, "any number of GPU loops");
        assert_eq!(Cost::None.at_once(&BUDGET), None);
        assert_eq!(Cost::Window.at_once(&BUDGET), Some(0), "never");
        assert_eq!(Cost::Region.at_once(&BUDGET), BUDGET.region.at_once);
        let cpu = |c: Cost| c.cpu(&BUDGET).unwrap_or(Duration::MAX);
        for pair in Cost::ALL.windows(2) {
            assert!(cpu(pair[0]) <= cpu(pair[1]), "cheapest first: {pair:?}");
        }
        assert!(
            cpu(Cost::Region) <= BUDGET.frame.cpu,
            "one region fits the frame"
        );
    }
}
