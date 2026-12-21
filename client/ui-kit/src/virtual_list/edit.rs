//! Changing the rows: loading older or newer pages, replacing loaded rows, rows arriving at the
//! bottom, a row changing height, a row deleted. Each keeps what is on screen where it is.

use std::ops::Range;

use gpui::Context;

use super::drawn::shift;
use super::{VirtualList, VirtualListEvent, hold};
use crate::ActiveTheme as _;
use crate::motion::{Presence, choreography};

impl VirtualList {
    /// Replaces the loaded rows at `range` (loaded indices) with `count` rows: older or newer
    /// rows loaded, the far end dropped, rows in between added or changed. Not arrivals: nothing
    /// fades in or counts as unseen. The rows on screen stay where they are, unless they were
    /// replaced. The whole set grows or shrinks by the difference; say how many are unloaded
    /// either side with [`Self::set_unloaded`].
    pub fn splice(&mut self, range: Range<usize>, count: usize, cx: &mut Context<Self>) {
        let len = self.state.item_count();
        let range = range.start.min(len)..range.end.min(len);
        if range.is_empty() && count == 0 {
            return;
        }
        self.pin_view();
        self.state.splice(range.clone(), count);
        self.total = self.total + count - range.len();
        self.moved(&range, count);
        self.hints.added(count);
        cx.notify();
    }

    /// How many rows of the whole set are not loaded before the oldest loaded row and after the
    /// newest (the owner's count, or its estimate). Asks for more again on either side
    /// ([`VirtualListEvent::NeedOlder`], [`VirtualListEvent::NeedNewer`]). Loaded rows keep
    /// their place, their fades and the keyboard's place; only their positions change.
    pub fn set_unloaded(&mut self, before: usize, after: usize, cx: &mut Context<Self>) {
        let loaded = self.state.item_count();
        self.first = before;
        self.after = after;
        self.total = before + loaded + after;
        self.waiting = false;
        self.waiting_newer = false;
        if after == 0 && self.is_at_bottom() {
            self.unseen = 0;
        }
        cx.notify();
    }

    /// Replaces every row with the `loaded` newest, `before` more unloaded above them, and shows
    /// the newest (jumping to the present). Each row counts at the last estimate until drawn.
    pub fn reset(&mut self, before: usize, loaded: usize, cx: &mut Context<Self>) {
        self.hints.reset(&self.state, loaded);
        self.state.scroll_to_end();
        self.first = before;
        self.after = 0;
        self.total = before + loaded;
        self.active = None;
        self.held = None;
        self.unseen = 0;
        self.waiting = false;
        self.waiting_newer = false;
        self.glide = None;
        self.drawn.borrow_mut().clear();
        self.fades.clear();
        cx.notify();
    }

    /// Loads `count` older rows above the oldest one. The rows on screen stay exactly where they
    /// are. After a failed load, `prepend(0)` lets the list ask again.
    pub fn prepend(&mut self, count: usize, cx: &mut Context<Self>) {
        let count = count.min(self.first);
        self.waiting = false;
        if count == 0 {
            return;
        }
        self.state.splice(0..0, count);
        self.first -= count;
        // Positions don't change; loaded indices move down by `count`.
        self.moved(&(0..0), count);
        self.hints.added(count);
        cx.notify();
    }

    /// Adds `count` new rows at the bottom: your own sends (§7.3 row 25, pending) and messages
    /// that came in (row 30) alike. At the bottom their room is made at once and they fade in
    /// where they land (`duration-arrive`; the reduced fade under reduce motion), so nothing
    /// slides; scrolled up, what you read stays put and they are counted as unseen (they show
    /// without a fade when you get there). To follow your own send from far up, call
    /// [`Self::jump_to_latest`] first.
    ///
    /// With the newest rows not loaded ([`Self::set_unloaded`]), they stay unloaded and are
    /// counted.
    pub fn push(&mut self, count: usize, cx: &mut Context<Self>) {
        if count == 0 {
            return;
        }
        if self.after > 0 {
            self.after += count;
            self.total += count;
            self.unseen += count;
            cx.notify();
            return;
        }
        let at_bottom = self.is_at_bottom();
        let len = self.state.item_count();
        self.state.splice(len..len, count);
        self.total += count;
        if at_bottom {
            let now = cx.background_executor().now();
            self.fades.arrive(len..len + count, now);
        } else {
            // Off screen: they need an estimate until the reader scrolls down to them.
            self.unseen += count;
            self.hints.added(count);
        }
        cx.notify();
    }

    /// The row at `position` changed height (a reaction, an edit): lays it out again. Nothing on
    /// screen moves.
    pub fn remeasure(&mut self, position: usize, cx: &mut Context<Self>) {
        if let Some(ix) = self.loaded_ix(position) {
            self.state.remeasure_items(ix..ix + 1);
            cx.notify();
        }
    }

    /// The row at `position` was deleted: it fades out where it is (§7.3 row 35), then it is
    /// taken out and its gap closes at once, and [`VirtualListEvent::Removed`] says so with its
    /// position then (the row keeps its fade through splices, prepends and
    /// [`Self::set_unloaded`]): keep its data until then. Off screen, or under reduce motion, it
    /// is taken out at once. A row not loaded is ignored: drop it and say so with
    /// [`Self::set_unloaded`].
    pub fn remove(&mut self, position: usize, cx: &mut Context<Self>) {
        let Some(ix) = self.loaded_ix(position) else {
            return;
        };
        if self.fades.is_leaving(ix) {
            return;
        }
        self.held = self.held.filter(|h| h.ix != ix);
        let policy = choreography::row_item(&cx.theme().motion).presence;
        let now = cx.background_executor().now();
        let presence = Presence::settled();
        presence.sample_at(true, &policy, now, false);
        let fades = !cx.reduce_motion() && !policy.exit.is_instant();
        if fades && self.drawn.borrow().contains(ix) {
            self.fades.leave(ix, presence);
            cx.notify();
        } else {
            self.take_out(ix, cx);
        }
    }

    /// Takes out the deleted row at loaded index `ix` (its fade has ended) and says so.
    pub(super) fn take_out(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.state.item_count() {
            return;
        }
        let position = self.first + ix;
        let removed = ix..ix + 1;
        self.state.splice(removed.clone(), 0);
        self.total -= 1;
        self.moved(&removed, 0);
        cx.emit(VirtualListEvent::Removed(position));
        cx.notify();
    }

    /// The loaded rows at `removed` were replaced by `added` rows: the keyboard's place, the
    /// rows drawn and the fades move with their rows.
    fn moved(&mut self, removed: &Range<usize>, added: usize) {
        self.active = self.active.and_then(|ix| shift(ix, removed, added));
        self.held = self
            .held
            .and_then(|h| shift(h.ix, removed, added).map(|ix| hold::Held { ix, ..h }));
        self.drawn.borrow_mut().splice(removed.clone(), added);
        self.fades.splice(removed, added);
    }

    /// Scrolled up to the end of the loaded rows with newer ones not loaded, GPUI keeps no
    /// anchor (it shows the end of whatever is loaded), so rows added below would jump the view
    /// to their end. Pins the view to the row under its top edge first.
    fn pin_view(&mut self) {
        let len = self.state.item_count();
        if self.after == 0 || self.state.logical_scroll_top().item_ix < len {
            return;
        }
        let top = self.drawn.borrow().top(self.state.viewport_bounds());
        if let Some(top) = top {
            self.state.scroll_to(top);
        }
    }
}
