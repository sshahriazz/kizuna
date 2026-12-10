//! Render counts per view (plan step C2.4): the harness that proves a
//! change redraws only the views that show it (a profile arriving, or the
//! round trip moving, never redraws the message pane).
//!
//! Each region's `render` calls [`rendered`] with its name. In the app that
//! is one global lookup and nothing else; a test that has called
//! [`RenderCounts::install`] gets every render counted, and asserts on the
//! difference ([`RenderCounts::since`]) around what it does.
//!
//! **What to measure.** A `notify` re-renders the view and every view above
//! it; a view embedded with `.cached(style)` is reused unless it was
//! notified itself. So the parents of a region always render with it, and
//! the counts that mean something are the regions': the views a test says
//! must not redraw are cached siblings of the one that changed, each
//! observing only its topics ([`crate::Feed`], [`crate::Watch`]). A window
//! draws after the update that notified it, so read the counts after
//! `run_until_parked`. Clicks, focus changes and resizes redraw the whole
//! window, bypassing every cache: drive the session, not the mouse.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{App, Global};

/// Every view's renders, by the name it gave [`rendered`], counted while a
/// test has installed it.
#[derive(Debug, Clone, Default)]
pub struct RenderCounts(Rc<RefCell<BTreeMap<&'static str, u64>>>);

/// Counting is on (tests).
struct Installed(RenderCounts);

impl Global for Installed {}

/// Counts a render of `view` (call it first in a region's `render`). A
/// no-op unless a test installed [`RenderCounts`].
///
/// The name must be unique among the views on screen: two views sharing
/// one are counted together, and a test can't tell which redrew. A view
/// shown more than once (a row per message) names itself apart, or is
/// counted as one view on purpose.
pub fn rendered(view: &'static str, cx: &App) {
    if let Some(Installed(counts)) = cx.try_global::<Installed>() {
        *counts.0.borrow_mut().entry(view).or_default() += 1;
    }
}

impl RenderCounts {
    /// Counts every render in this app from now on; the handle reads them.
    /// Installed already: the same counts (one per app, never reset).
    pub fn install(cx: &mut App) -> Self {
        if let Some(Installed(counts)) = cx.try_global::<Installed>() {
            return counts.clone();
        }
        let counts = Self::default();
        cx.set_global(Installed(counts.clone()));
        counts
    }

    /// How often `view` rendered so far.
    #[must_use]
    pub fn of(&self, view: &str) -> u64 {
        self.0.borrow().get(view).copied().unwrap_or(0)
    }

    /// Every view's count now, to compare with later ([`RenderCounts::since`]).
    #[must_use]
    pub fn snapshot(&self) -> BTreeMap<&'static str, u64> {
        self.0.borrow().clone()
    }

    /// The views that rendered since `before`, each with how many times;
    /// those that didn't are left out.
    #[must_use]
    pub fn since(&self, before: &BTreeMap<&'static str, u64>) -> BTreeMap<&'static str, u64> {
        self.0
            .borrow()
            .iter()
            .filter_map(|(view, now)| {
                let more = now.saturating_sub(before.get(view).copied().unwrap_or(0));
                (more > 0).then_some((*view, more))
            })
            .collect()
    }
}
