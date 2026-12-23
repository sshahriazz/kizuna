//! The rows' views, kept by row key while their rows are in the model's window, so a row that
//! scrolls out and back keeps its motion's state (and never replays a moment). What came in at
//! the bottom is remembered until its row first draws (within the list's arrival window), and a
//! jump to a row until it draws. Each time the list draws is a pass: a row changed while it
//! wasn't drawn in the pass before is shown settled.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext as _, Entity, IntoElement as _, Pixels, SharedString,
    StyleRefinement, Styled as _, Window,
};
use kizuna_client_view::channel::RowKey;
use kizuna_ui_kit::virtual_list::RowShown;

use super::Acts;
use super::cache::Prepared;
use super::motion::Arrival;
use super::view::RowView;

/// The rows' views and what the screen knows of their moments before they draw.
#[derive(Default)]
pub struct RowViews {
    views: HashMap<RowKey, Entity<RowView>>,
    /// Rows that came in at the bottom and haven't drawn yet.
    arrivals: HashMap<RowKey, Arrival>,
    /// When someone else's message last came in at the bottom (row 30's calm).
    last_arrival: Option<Instant>,
    /// Rows jumped to that haven't drawn yet: they show the jumped-to tint when they do.
    jumps: HashSet<RowKey>,
    /// The list's passes so far (each time it draws its rows).
    pass: u64,
    /// The list's width, measured each frame before it draws.
    pub width: Rc<Cell<Pixels>>,
}

impl RowViews {
    /// The view of the row `key`, showing `prepared` as `shown` (made the first time it draws).
    pub fn view(
        &mut self,
        key: RowKey,
        prepared: &Rc<Prepared>,
        shown: RowShown,
        acts: &Acts,
        cx: &mut App,
    ) -> Entity<RowView> {
        let now = cx.background_executor().now();
        let pass = self.pass;
        if let Some(view) = self.views.get(&key) {
            view.update(cx, |view, _| {
                let live = view.seen + 1 >= pass;
                view.seen = pass;
                view.set(prepared, shown, now, live);
            });
            return view.clone();
        }
        let arrived = self.arrivals.remove(&key).filter(|a| now <= a.until);
        let jumped = self.jumps.remove(&key);
        let (prepared, acts, width) = (Rc::clone(prepared), acts.clone(), Rc::clone(&self.width));
        let view = cx.new(|_| {
            let mut view = RowView::new(prepared, acts, width, arrived, now);
            view.shown = shown;
            view.seen = pass;
            if let Some(motion) = view.motion().filter(|_| jumped) {
                motion.jumped();
            }
            view
        });
        self.views.insert(key, view.clone());
        view
    }

    /// `view` as the list lays it out: cached at the height it measured, at this width, unless
    /// it must draw afresh (or the accessibility tree is on).
    pub fn element(&self, view: &Entity<RowView>, window: &Window, cx: &App) -> AnyElement {
        let width = self.width.get();
        let row = view.read(cx);
        let fixed = !row.redraw
            && !window.is_a11y_active()
            && !row
                .motion()
                .is_some_and(super::motion::RowMotion::reshaping);
        let height = (fixed && row.drawn_width == Some(width))
            .then(|| row.height.get())
            .filter(|height| *height > Pixels::ZERO);
        row.cached_at.set(height);
        match height {
            Some(height) => view
                .clone()
                .cached(StyleRefinement::default().w_full().h(height))
                .into_any_element(),
            None => view.clone().into_any_element(),
        }
    }

    /// The list starts a pass: it draws its rows again.
    pub fn next_pass(&mut self) {
        self.pass += 1;
    }

    /// Rows `keys` came in at the bottom with the reader there, at `now`: each fades in, with
    /// the fresh tint (if `tint`: not under reduce motion) unless someone else's came just
    /// before it (`quiet`). One not drawn within `window` (the list's arrival window) is simply
    /// there when it is.
    pub fn arrived(
        &mut self,
        keys: impl IntoIterator<Item = (RowKey, bool)>,
        now: Instant,
        quiet: std::time::Duration,
        tint: bool,
        window: std::time::Duration,
    ) {
        self.arrivals.retain(|_, a| now <= a.until);
        for (key, yours) in keys {
            let tinted = tint
                && (yours
                    || self
                        .last_arrival
                        .is_none_or(|last| now.saturating_duration_since(last) >= quiet));
            if !yours {
                self.last_arrival = Some(now);
            }
            self.arrivals.insert(
                key,
                Arrival {
                    at: now,
                    yours,
                    tinted,
                    until: now + window,
                },
            );
        }
    }

    /// You reacted with `emoji` on the row `key`: its chip pops when it shows as yours.
    pub fn you_reacted(&self, key: RowKey, emoji: SharedString, cx: &App) {
        if let Some(motion) = self.views.get(&key).and_then(|v| v.read(cx).motion()) {
            motion.you_reacted(emoji);
        }
    }

    /// The row `key` was jumped to: it shows the jumped-to tint, settling (as it first draws,
    /// if it hasn't yet).
    pub fn jumped(&mut self, key: RowKey, cx: &mut App) {
        let Some(view) = self.views.get(&key) else {
            self.jumps.insert(key);
            return;
        };
        view.update(cx, |view, cx| {
            if let Some(motion) = view.motion() {
                motion.jumped();
                cx.notify();
            }
        });
    }

    /// The row `key` draws again, afresh (what it reads beside its row changed: who reacted,
    /// its reactions bar to take focus).
    pub fn refresh(&self, key: RowKey, cx: &mut App) {
        if let Some(view) = self.views.get(&key) {
            view.update(cx, |view, cx| {
                view.redraw = true;
                cx.notify();
            });
        }
    }

    /// The arrival of row `key` waiting for its row to draw (tests).
    #[cfg(test)]
    pub fn arrival(&self, key: &RowKey) -> Option<Arrival> {
        self.arrivals.get(key).copied()
    }

    /// Forgets the views (and arrivals) of rows not among `keep`: the model's window.
    pub fn keep(&mut self, keep: impl IntoIterator<Item = RowKey>) {
        let keep: HashSet<RowKey> = keep.into_iter().collect();
        self.views.retain(|key, _| keep.contains(key));
        self.arrivals.retain(|key, _| keep.contains(key));
        self.jumps.retain(|key| keep.contains(key));
    }
}
