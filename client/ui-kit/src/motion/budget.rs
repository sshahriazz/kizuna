//! Cost classes and the frame budget (docs/04 §7.3 "Cost", §7.4). Each animation names what it
//! re-renders each frame; a window runs at most the budget's number of each class at once, and
//! the next one "starts at its end state". The numbers are the `budget` tokens
//! (`theme.motion.budget`).
//!
//! Bookings are kept by owner (one caller-owned sampler): an owner that starts again, because
//! it was interrupted, toggled back or retargeted, replaces its own booking instead of taking a
//! second slot.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Global, Window, WindowId};

use crate::theme::ActiveTheme;
use crate::tokens::MotionBudget;

/// What runs each frame while an animation plays, cheapest first (§7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cost {
    /// Nothing: the change happens in one render.
    None,
    /// Inside another animation's frames, so it books nothing of its own: a pane's content
    /// fading in with the pane's surface (§7.3 "Region (the pane only)"), a banner's text
    /// with its spring. Use it only where the run it rides on is booked.
    Rides,
    /// No render or layout: GPUI moves an SVG sprite in the scene it has (timed transforms).
    Gpu,
    /// A small view (an overlay, the pill, a toast, a burst) and its thin parents.
    Leaf,
    /// The message list's frame, every other visible row reused from its cache.
    Row,
    /// One cached region (the sidebar's list, the message list, the rail).
    Region,
    /// A pane (the sidebar, the right panel) opening or closing: the pane's thin view and the
    /// shell's, its content drawn once (§7.3 rows 1–4). Panes have slots of their own, so a
    /// banner or a first-load fade never makes a pane snap.
    Pane,
    /// A full redraw every frame: never allowed.
    Window,
}

impl Cost {
    pub const ALL: [Self; 8] = [
        Self::None,
        Self::Rides,
        Self::Gpu,
        Self::Leaf,
        Self::Row,
        Self::Region,
        Self::Pane,
        Self::Window,
    ];

    /// How many may run at once in a window; `None`: any number. A window-wide animation is
    /// never allowed (0).
    #[must_use]
    pub const fn at_once(self, budget: &MotionBudget) -> Option<u32> {
        match self {
            Self::None | Self::Rides | Self::Gpu => None,
            Self::Leaf => budget.leaf.at_once,
            Self::Row => budget.row.at_once,
            Self::Region => budget.region.at_once,
            Self::Pane => budget.pane.at_once,
            Self::Window => Some(0),
        }
    }

    /// The CPU an animated frame of this class may take (`None` for a window-wide one, which
    /// never runs). One that rides adds nothing to the frame it rides in.
    #[must_use]
    pub const fn cpu(self, budget: &MotionBudget) -> Option<Duration> {
        match self {
            Self::None | Self::Rides => Some(Duration::ZERO),
            Self::Gpu => Some(budget.gpu.cpu),
            Self::Leaf => Some(budget.leaf.cpu),
            Self::Row => Some(budget.row.cpu),
            Self::Region => Some(budget.region.cpu),
            Self::Pane => Some(budget.pane.cpu),
            Self::Window => None,
        }
    }
}

/// Who holds a booking: one caller-owned sampler, by the address of its shared state. Clones of
/// a sampler share it, so they are the same owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Owner(usize);

impl Owner {
    /// The owner whose state is `state`.
    #[must_use]
    pub fn of<T: ?Sized>(state: &Rc<T>) -> Self {
        Self(Rc::as_ptr(state).cast::<()>().addr())
    }

    /// An owner from a plain number (tests).
    #[must_use]
    pub const fn numbered(n: usize) -> Self {
        Self(n)
    }
}

#[derive(Debug, Clone, Copy)]
struct Booking<K> {
    window: K,
    owner: Owner,
    cost: Cost,
    until: Instant,
}

/// The animations running in each window, by class and owner, each until it ends.
#[derive(Debug)]
pub struct Ledger<K> {
    running: Vec<Booking<K>>,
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
    /// Lets `owner`'s animation of `cost` in `window` run until `until`, if fewer than `limit` of
    /// its class are running there at `now`; refused, it should draw its end state. An owner
    /// that already holds a slot of that class keeps it, with the new end.
    pub fn admit(
        &mut self,
        window: K,
        owner: Owner,
        cost: Cost,
        now: Instant,
        until: Instant,
        limit: u32,
    ) -> bool {
        self.running.retain(|b| b.until > now);
        let own = |b: &Booking<K>| b.window == window && b.owner == owner;
        if let Some(mine) = self.running.iter_mut().find(|b| own(b))
            && mine.cost == cost
        {
            mine.until = until;
            return true;
        }
        self.running.retain(|b| !own(b));
        if self.running(window, cost) >= limit as usize {
            return false;
        }
        self.running.push(Booking {
            window,
            owner,
            cost,
            until,
        });
        true
    }

    /// How many of `cost` are booked in `window` (expired ones count until the next admit).
    #[must_use]
    pub fn running(&self, window: K, cost: Cost) -> usize {
        self.running
            .iter()
            .filter(|b| b.window == window && b.cost == cost)
            .count()
    }
}

/// Books `owner`'s animation of `cost` in `window` until `until`; `false` means the class is
/// full there and the animation should draw its end state now. Classes with no limit always
/// pass; an owner already booked in the class keeps its slot.
pub fn admit(cost: Cost, owner: Owner, until: Instant, window: &Window, cx: &mut App) -> bool {
    let Some(limit) = cost.at_once(&cx.theme().motion.budget) else {
        return true;
    };
    let now = cx.background_executor().now();
    let id = window.window_handle().window_id();
    cx.default_global::<Ledger<WindowId>>()
        .admit(id, owner, cost, now, until, limit)
}

/// How many of `cost` are booked in `window` now (tests and the Gallery).
#[must_use]
pub fn running(cost: Cost, window: &Window, cx: &mut App) -> usize {
    let now = cx.background_executor().now();
    let id = window.window_handle().window_id();
    let ledger = cx.default_global::<Ledger<WindowId>>();
    ledger.running.retain(|b| b.until > now);
    ledger.running(id, cost)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::BUDGET;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_ninth_leaf_starts_at_its_end_and_a_slot_frees_when_one_ends() {
        let t0 = Instant::now();
        let limit = Cost::Leaf.at_once(&BUDGET).expect("leaves are limited");
        let mut ledger = Ledger::<u8>::default();
        for i in 0..limit {
            let owner = Owner::numbered(i as usize);
            assert!(ledger.admit(1, owner, Cost::Leaf, t0, t0 + MS * (100 + i), limit));
        }
        let ninth = Owner::numbered(99);
        assert!(
            !ledger.admit(1, ninth, Cost::Leaf, t0, t0 + MS * 100, limit),
            "the ninth"
        );
        assert!(
            ledger.admit(2, ninth, Cost::Leaf, t0, t0 + MS * 100, limit),
            "another window"
        );
        assert!(ledger.admit(1, ninth, Cost::Leaf, t0 + MS * 100, t0 + MS * 200, limit));
    }

    #[test]
    fn an_owner_that_starts_again_keeps_its_one_slot() {
        let t0 = Instant::now();
        let mut ledger = Ledger::<u8>::default();
        let pane = Owner::numbered(1);
        // Region allows one: toggling the same pane open, shut and open again never refuses it.
        for i in 0..5 {
            let now = t0 + MS * (10 * i);
            assert!(ledger.admit(1, pane, Cost::Region, now, now + MS * 300, 1));
            assert_eq!(ledger.running(1, Cost::Region), 1, "one booking");
        }
        assert!(
            !ledger.admit(
                1,
                Owner::numbered(2),
                Cost::Region,
                t0 + MS * 50,
                t0 + MS * 400,
                1
            ),
            "another region still waits"
        );
        assert!(ledger.admit(
            1,
            Owner::numbered(2),
            Cost::Region,
            t0 + MS * 400,
            t0 + MS * 500,
            1
        ));
    }

    #[test]
    fn a_pane_never_waits_for_a_region_and_both_panes_move_at_once() {
        let t0 = Instant::now();
        let mut ledger = Ledger::<u8>::default();
        let (banner, sidebar, right) = (Owner::numbered(1), Owner::numbered(2), Owner::numbered(3));
        let region = BUDGET.region.at_once.expect("regions are limited");
        let panes = BUDGET.pane.at_once.expect("panes are limited");
        assert!(panes >= 2, "the sidebar and the right panel together");
        // The connection banner holds the region slot…
        assert!(ledger.admit(1, banner, Cost::Region, t0, t0 + MS * 400, region));
        // …and both panes still run.
        assert!(ledger.admit(1, sidebar, Cost::Pane, t0, t0 + MS * 400, panes));
        assert!(ledger.admit(1, right, Cost::Pane, t0, t0 + MS * 400, panes));
        assert_eq!(ledger.running(1, Cost::Region), 1);
        assert_eq!(ledger.running(1, Cost::Pane), 2);
    }

    #[test]
    fn one_that_rides_books_nothing() {
        let t0 = Instant::now();
        let mut ledger = Ledger::<u8>::default();
        assert!(ledger.admit(1, Owner::numbered(1), Cost::Region, t0, t0 + MS * 300, 1));
        assert_eq!(Cost::Rides.at_once(&BUDGET), None, "never refused");
        assert_eq!(ledger.running(1, Cost::Rides), 0);
    }

    #[test]
    fn classes_follow_the_budget() {
        assert_eq!(Cost::Gpu.at_once(&BUDGET), None, "any number of GPU loops");
        assert_eq!(Cost::None.at_once(&BUDGET), None);
        assert_eq!(Cost::Window.at_once(&BUDGET), Some(0), "never");
        assert_eq!(Cost::Region.at_once(&BUDGET), BUDGET.region.at_once);
        assert_eq!(Cost::Pane.at_once(&BUDGET), BUDGET.pane.at_once);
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
