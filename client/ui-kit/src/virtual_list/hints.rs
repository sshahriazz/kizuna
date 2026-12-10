//! Height estimates for rows not laid out yet (docs/04 §9.6): GPUI counts a row it has never
//! measured at its size hint, or at zero without one, so the list gives such rows the mean
//! height of the rows drawn and the scrollbar is near right before they are measured.
//!
//! What it costs, and when it is paid:
//!
//! - GPUI takes one hint for every row (`ListState::with_uniform_item_height`), and that call
//!   also turns each row already measured back into a hinted one (keeping its height as the
//!   hint). Rows on screen are laid out every frame anyway; rows in the overdraw that were
//!   measured are laid out once more the next time the list draws (up to `list_overdraw` either
//!   side, about twice a screenful of rows: `just bench-list` measured 0.5–0.8 ms on top of the
//!   frame). So the list hints only when it must, and never while the reader is scrolling.
//! - **The width changed** (and the first frame, which has no width before): hinted at once,
//!   after the list's layout, in the same frame (the scrollbar, painted after, already counts
//!   it). GPUI forgets every height then, and those rows are measured again anyway, so it costs
//!   no render of its own: opening a channel draws once.
//! - **Rows without a hint arrived in number** ([`HINT_AFTER`] or more: a page of history, a
//!   large splice; a few rows pushed while scrolled up count at zero until drawn, which the bar
//!   barely shows): hinted once the reader has left the list still for `delay-list-settle` (no
//!   wheel, bar, keys or glide), before that frame's layout, so the overdraw is laid out again
//!   in a frame nobody watches scroll. Pages load mid-flick; hinting then made every page's next
//!   frame the flick's slowest. Until then those rows count at zero (the bar is short by what
//!   has loaded ahead of the reader). Loaded when the reader has already been still that long,
//!   they are hinted in their first frame. While a hint waits, the list checks the time once a
//!   display frame with a frame callback (no render) and draws once when it is time; it doesn't
//!   wait while the thumb is held or a glide runs (each of those draws every frame anyway), nor
//!   while nothing has given an estimate yet (no row has been drawn).
//! - Settling is measured on the executor's clock, so it is the same time at any refresh rate,
//!   and tests drive it with `advance_clock`.
//! - A moved mean is no reason to hint again: GPUI keeps a row's hint once it has one, so a new
//!   mean would only reach rows without one.
//! - [`super::VirtualList::reset`] gives every row the last estimate as it resets (nothing is
//!   measured then, so nothing is laid out twice). There is no seed before the first frame:
//!   GPUI forgets every hint on its first layout (it has no width before), so the first frame's
//!   rows give the first estimate.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, ListState, Pixels, WeakEntity, Window};

use super::VirtualList;
use super::drawn::Frame;
use crate::ActiveTheme as _;

/// Fewer rows than this without a hint count at zero until they are drawn.
pub(super) const HINT_AFTER: usize = 8;

/// The list's estimate bookkeeping, shared with the after-layout check, the scroll handler, the
/// bar and the frame callback.
#[derive(Debug, Default)]
pub(super) struct Hints {
    /// Rows added since the last hint that have none (GPUI gives a spliced row no height).
    unhinted: Cell<usize>,
    /// The width the hints were given at.
    width: Cell<Option<Pixels>>,
    /// The last estimate given.
    last: Cell<Option<Pixels>>,
    /// The reader moved the list since the clock was last read (the wheel and the bar have no
    /// clock at hand; the next render or frame callback stamps it).
    moved: Cell<bool>,
    /// When the reader last moved the list; `None`: never (a list nobody has scrolled is still).
    last_moved: Cell<Option<Instant>>,
    /// A frame callback is waiting to check the time.
    counting: Cell<bool>,
}

impl Hints {
    /// `rows` rows without a hint were added.
    pub fn added(&self, rows: usize) {
        self.unhinted.set(self.unhinted.get().saturating_add(rows));
    }

    /// The reader moved the list (the wheel, the bar, the keys) or a glide did: a waiting hint
    /// waits until the list has been still for `delay-list-settle` again.
    pub fn moved(&self) {
        self.moved.set(true);
    }

    /// Rows arrived in number and wait for their hint.
    fn waiting(&self) -> bool {
        self.unhinted.get() >= HINT_AFTER
    }

    /// The estimate a hint would give now: the mean of the rows in `frame`, or else the last
    /// one given.
    fn estimate(&self, frame: &Frame) -> Option<Pixels> {
        frame.estimate().or(self.last.get())
    }

    /// Whether the reader has left the list still for `delay-list-settle`, by the executor's
    /// clock.
    fn settled(&self, cx: &App) -> bool {
        let now = cx.background_executor().now();
        if self.moved.take() {
            self.last_moved.set(Some(now));
        }
        let settle = cx.theme().motion.delay.list_settle;
        self.last_moved
            .get()
            .is_none_or(|moved| now.saturating_duration_since(moved) >= settle)
    }

    /// After the list laid out this frame (`frame` holds its rows): if the width changed, gives
    /// every row without a height the mean of the rows drawn. Returns whether it did.
    pub fn apply(&self, state: &ListState, frame: &Frame) -> bool {
        let width = state.viewport_bounds().size.width;
        if self.width.get() == Some(width) {
            return false;
        }
        let Some(estimate) = frame.estimate() else {
            return false;
        };
        self.hint(state, estimate);
        self.width.set(Some(width));
        true
    }

    /// Before the list lays out (`frame` holds the last frame's rows): if rows arrived in
    /// number and the reader has left the list still for `delay-list-settle`, gives every row
    /// without a height the mean of the rows last drawn. Returns whether it did.
    pub fn settle(&self, state: &ListState, frame: &Frame, cx: &App) -> bool {
        // Read first, every render: it stamps a move the wheel or the bar made since.
        let settled = self.settled(cx);
        if !self.waiting() || !settled {
            return false;
        }
        let Some(estimate) = self.estimate(frame) else {
            return false;
        };
        self.hint(state, estimate);
        true
    }

    /// While a hint waits (with an estimate to give, and the list not drawing every frame
    /// already: `busy` is a held thumb or a glide), checks the time once a display frame with a
    /// frame callback (no render) and redraws `list` once the reader has been still long enough.
    pub fn count_frames(
        self: &Rc<Self>,
        frame: &Frame,
        busy: bool,
        list: WeakEntity<VirtualList>,
        window: &Window,
    ) {
        if busy || !self.waiting() || self.estimate(frame).is_none() {
            return;
        }
        self.arm(list, window);
    }

    /// Asks for one frame callback, unless one is already waiting.
    fn arm(self: &Rc<Self>, list: WeakEntity<VirtualList>, window: &Window) {
        if self.counting.replace(true) {
            return;
        }
        let hints = Rc::clone(self);
        window.on_next_frame(move |window, cx| hints.frame_passed(list, window, cx));
    }

    /// One display frame passed while a hint waits.
    fn frame_passed(self: Rc<Self>, list: WeakEntity<VirtualList>, window: &Window, cx: &mut App) {
        self.counting.set(false);
        if !self.waiting() {
            return;
        }
        if self.settled(cx) {
            list.update(cx, |_, cx| cx.notify()).ok();
        } else {
            self.arm(list, window);
        }
    }

    /// Resets `state` to `count` rows, each counted at the last estimate (before the first
    /// frame there is none: they are hinted after it).
    pub fn reset(&self, state: &ListState, count: usize) {
        if let Some(estimate) = self.last.get() {
            state.reset_with_uniform_height(count, estimate);
            self.unhinted.set(0);
        } else {
            state.reset(count);
            self.unhinted.set(count);
        }
    }

    /// Gives every row without a height `estimate`.
    fn hint(&self, state: &ListState, estimate: Pixels) {
        // A shared handle: this sets the list's own state.
        drop(state.clone().with_uniform_item_height(estimate));
        self.unhinted.set(0);
        self.last.set(Some(estimate));
    }
}
