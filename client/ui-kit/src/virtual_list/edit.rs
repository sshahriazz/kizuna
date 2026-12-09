//! Changing the rows: loading older or newer pages, replacing loaded rows, rows arriving at the
//! bottom, a row changing height, a row deleted. Each keeps what is on screen where it is.

use std::ops::Range;

use gpui::Context;

use super::drawn::shift;
use super::{VirtualList, VirtualListEvent};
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
        self.state.splice(range.clone(), count);
        self.total = self.total + count - range.len();
        self.moved(&range, count);
        self.unhinted = true;
        cx.notify();
    }

    /// How many rows of the whole set are not loaded before the oldest loaded row and after the
    /// newest (the owner's count, or its estimate). Asks for more again on either side
    /// ([`VirtualListEvent::NeedOlder`], [`VirtualListEvent::NeedNewer`]).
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
    /// the newest (jumping to the present).
    pub fn reset(&mut self, before: usize, loaded: usize, cx: &mut Context<Self>) {
        self.state.reset(loaded);
        self.state.scroll_to_end();
        self.first = before;
        self.after = 0;
        self.total = before + loaded;
        self.active = None;
        self.unseen = 0;
        self.waiting = false;
        self.waiting_newer = false;
        self.glide = None;
        self.drawn.borrow_mut().clear();
        self.fades.clear();
        self.unhinted = true;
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
        self.active = self.active.map(|a| a + count);
        self.drawn.borrow_mut().splice(0..0, count);
        self.unhinted = true;
        cx.notify();
    }

    /// Adds `count` new rows at the bottom, there at once (your own sends). At the bottom they
    /// come into view; scrolled up they are counted as unseen.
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
        if !at_bottom {
            // Off screen: they need an estimate until the reader scrolls down to them.
            self.unseen += count;
            self.unhinted = true;
        }
        cx.notify();
    }

    /// Adds `count` rows that just came in (someone else's messages): as [`Self::push`], and at
    /// the bottom they fade in where they land (§7.3 row 30; the reduced fade under reduce
    /// motion). Their room is made at once, so nothing slides.
    pub fn arrive(&mut self, count: usize, cx: &mut Context<Self>) {
        if self.after == 0 && self.is_at_bottom() {
            self.fades.arrive(self.total..self.total + count);
        }
        self.push(count, cx);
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
    /// taken out and its gap closes at once, and [`VirtualListEvent::Removed`] says so: keep its
    /// data until then. Off screen, or under reduce motion, it is taken out at once. A row not
    /// loaded is ignored: drop it and say so with [`Self::set_unloaded`].
    pub fn remove(&mut self, position: usize, cx: &mut Context<Self>) {
        let Some(ix) = self.loaded_ix(position) else {
            return;
        };
        if self.fades.is_leaving(position) {
            return;
        }
        let policy = choreography::row_item(&cx.theme().motion).presence;
        let now = cx.background_executor().now();
        let presence = Presence::settled();
        presence.sample_at(true, &policy, now, false);
        let fades = !cx.reduce_motion() && !policy.exit.is_instant();
        if fades && self.drawn.borrow().contains(ix) {
            self.fades.leave(position, presence);
            cx.notify();
        } else {
            self.take_out(position, cx);
        }
    }

    /// Takes out the deleted row at `position` (its fade has ended) and says so.
    pub(super) fn take_out(&mut self, position: usize, cx: &mut Context<Self>) {
        let Some(ix) = self.loaded_ix(position) else {
            self.fades.forget(position);
            return;
        };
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
        self.drawn.borrow_mut().splice(removed.clone(), added);
        let positions = self.first + removed.start..self.first + removed.end;
        self.fades.splice(&positions, added);
    }
}
