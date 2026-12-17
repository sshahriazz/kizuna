//! The newest rows: whether the reader is there, what the jump pill offers, and going back
//! down (docs/04 §7.3 row 23): within two screens the scroll glides on `spring-settle`
//! (Region: only the list redraws); farther, or under reduce motion, it jumps.

use gpui::{Context, Pixels, Window, point, px};

use super::{Jump, VirtualList, VirtualListEvent};
use crate::ActiveTheme as _;
use crate::motion::Spring;
use crate::motion::choreography::{self, Sprung};

/// Farther than this many screens from the newest rows, going back jumps instead of gliding.
const GLIDE_SCREENS: f32 = 2.0;

impl VirtualList {
    /// Whether the newest row is in view and new ones will stay in view.
    #[must_use]
    pub fn is_at_bottom(&self) -> bool {
        self.after == 0 && self.state.logical_scroll_top().item_ix >= self.state.item_count()
    }

    /// Whether the reader has scrolled away from the newest rows (more than the last one is out
    /// of view), so "Jump to present" shows.
    #[must_use]
    pub fn is_away(&self) -> bool {
        let len = self.state.item_count();
        self.after > 0
            || (len > 0 && !self.is_at_bottom() && !self.drawn.borrow().contains(len - 1))
    }

    /// What the jump pill offers, if it shows: rows that arrived while scrolled up, or else the
    /// way back from far up.
    #[must_use]
    pub fn jump(&self) -> Option<Jump> {
        if self.unseen > 0 {
            Some(Jump::New(self.unseen))
        } else if self.is_away() {
            Some(Jump::Present)
        } else {
            None
        }
    }

    /// Back to the newest row (the pill): the reader moved the list
    /// ([`VirtualListEvent::ReaderMoved`]). With the newest rows not loaded, asks the owner for
    /// them ([`VirtualListEvent::NeedLatest`]).
    pub fn jump_to_latest(&mut self, cx: &mut Context<Self>) {
        if self.after > 0 {
            cx.emit(VirtualListEvent::NeedLatest);
            self.glide = None;
            self.hints.moved();
            self.state.scroll_to_end();
        } else {
            self.go_to_newest(cx);
        }
        self.unseen = 0;
        cx.emit(VirtualListEvent::ReaderMoved);
        cx.notify();
    }

    /// Scrolls to the newest loaded row: a glide when it is near, else a jump.
    pub(super) fn go_to_newest(&mut self, cx: &mut Context<Self>) {
        // A jump or a glide moves the list: a waiting hint waits for it to be still (`hints.rs`).
        self.hints.moved();
        let viewport = f32::from(self.state.viewport_bounds().size.height);
        let distance = self.max_scroll() - self.scrolled();
        let near = distance > 0.0 && distance <= viewport * GLIDE_SCREENS;
        if near && !cx.reduce_motion() {
            self.took_over.set(false);
            self.glide = Some(Spring::from(distance));
        } else {
            self.glide = None;
            self.state.scroll_to_end();
        }
    }

    /// Moves a glide on by one frame, before the list lays out: the spring is the distance still
    /// to go. The reader scrolling meanwhile ends it where they put it: the wheel, a drag on the
    /// bar, or a press on its track (pressed and released within one frame, which only the
    /// bar's one-shot flag sees).
    pub(super) fn step_glide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(left) = self.glide.clone() else {
            return;
        };
        if self.took_over.get() || self.state.is_scrollbar_dragging() {
            self.glide = None;
            return;
        }
        let policy = choreography::sprung(&cx.theme().motion, Sprung::ScrollToLatest);
        let left: f32 = left.sample(0.0_f32, &policy, window, cx);
        if left <= 0.0 {
            self.glide = None;
            self.state.scroll_to_end();
            return;
        }
        let y = (self.max_scroll() - left).max(0.0);
        self.state
            .set_offset_from_scrollbar(point(Pixels::ZERO, -px(y)));
    }

    /// Stops a glide (the keyboard or a load moved the list).
    pub(super) fn stop_glide(&mut self) {
        self.glide = None;
    }

    /// How far down the list can scroll, in px (rows not measured count at their estimate).
    fn max_scroll(&self) -> f32 {
        f32::from(self.state.max_offset_for_scrollbar().y)
    }

    /// How far down the list is scrolled, in px.
    fn scrolled(&self) -> f32 {
        f32::from(self.scroll_offset())
    }

    /// Announces a change in what the jump pill offers.
    pub(super) fn announce_jump(&mut self, cx: &mut Context<Self>) {
        let jump = self.jump();
        if jump != self.announced {
            self.announced = jump;
            cx.emit(VirtualListEvent::JumpChanged);
        }
    }
}
