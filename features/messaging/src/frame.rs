//! After each frame the list draws, the screen looks at where the list now is:
//!
//! - **The model's window** (at most `Window::MAX_ROWS` rows built) follows the reader: centred
//!   on the rows on screen, it moves once they come within a quarter of the window of its edge,
//!   so the list's overdraw never reaches past it. A row drawn outside it anyway (a long jump)
//!   is drawn at the list's row estimate, not 0 px, and laid out again once the window is there.
//! - **The first-unread pill** shows while the first unread message is above the screen: above
//!   the loaded rows (the model says so), or its row (the first message under the "New
//!   messages" divider) above the first row on screen.
//! - **Jumping to the first unread** (the pill, or Enter or Space on it; G48) lands on the first
//!   message under the divider where it is loaded. Where it isn't, the engine loads the page
//!   around it in one go (`Intent::JumpToFirstUnread`, the page around its seq) in place of
//!   the window, and the list goes there once it comes; a page that couldn't be loaded is said
//!   politely and the list stays where it was. Landing selects that message as the keyboard's
//!   place with the jumped-to tint (§7.3 row 22) and says it politely ("New messages: …"). The
//!   reader moving the list, another jump or leaving the channel calls it off (the store drops
//!   its page).

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use gpui::{Context, Pixels};
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::channel::{RowKey, words};
use kizuna_session::{Intent, Outcome, Page};

use crate::screen::ChannelScreen;

/// How near the window's edge (in rows) the screen may come before the window moves.
const MARGIN: usize = ListWindow::MAX_ROWS / 4;

/// What the list's rows share with the screen as they draw.
#[derive(Default)]
pub struct Frame {
    /// Rows not loaded above the oldest loaded one, as the list counts them: a model row's
    /// position in the list is this plus its index.
    pub before: Cell<usize>,
    /// Positions the list drew before their rows were in the model's window.
    pub missed: RefCell<BTreeSet<usize>>,
    /// The height such a row is drawn at: the list's row estimate.
    pub estimate: Cell<Pixels>,
}

impl ChannelScreen {
    /// The list drew a frame.
    pub(crate) fn after_frame(&mut self, cx: &mut Context<Self>) {
        // → asked for a row's reactions bar that didn't draw this frame: it no longer waits.
        self.tips.borrow_mut().entering = None;
        self.recentre(cx);
        self.top_pill(cx);
    }

    /// Moves the model's window ahead of the reader, if it needs to, and lays out again the
    /// rows drawn before they were in it.
    fn recentre(&mut self, cx: &mut Context<Self>) {
        let missed = std::mem::take(&mut *self.frame.missed.borrow_mut());
        let (on_screen, estimate) = {
            let list = self.list.read(cx);
            (list.rows_on_screen(), list.row_estimate())
        };
        if let Some(estimate) = estimate {
            self.frame.estimate.set(estimate);
        }
        let before = self.frame.before.get();
        let seen = on_screen.iter().chain(missed.iter());
        let (Some(low), Some(high)) = (seen.clone().min(), seen.max()) else {
            return;
        };
        let (low, high) = (low.saturating_sub(before), high.saturating_sub(before));
        let total = self.view.borrow().model().keys.len();
        let window = self.args.window;
        let near_start = window.start() > 0 && low < window.start() + MARGIN;
        let near_end = window.end() < total && high + MARGIN >= window.end();
        if !(near_start || near_end || low < window.start() || high >= window.end()) {
            return;
        }
        let centre = low + (high - low) / 2;
        let start = centre
            .saturating_sub(ListWindow::MAX_ROWS / 2)
            .min(total.saturating_sub(ListWindow::MAX_ROWS));
        let moved = ListWindow::new(start, ListWindow::MAX_ROWS);
        if moved == window {
            return;
        }
        self.args.window = moved;
        self.sync(cx);
        // The rows drawn blank are built now: lay them out at their own height.
        let built: Vec<usize> = missed
            .into_iter()
            .filter(|p| {
                p.checked_sub(before)
                    .is_some_and(|i| i >= moved.start() && i < moved.end() && i < total)
            })
            .collect();
        if !built.is_empty() {
            self.list.update(cx, |list, cx| {
                for position in built {
                    list.remeasure(position, cx);
                }
            });
        }
    }

    /// Where the first unread message is among the loaded rows: the first message under the
    /// "New messages" divider (a day divider may come between), else the divider itself.
    pub(crate) fn first_unread_row(&self) -> Option<usize> {
        let at = self.divider?;
        let view = self.view.borrow();
        let first = view
            .model()
            .keys
            .iter()
            .enumerate()
            .skip(at + 1)
            .find(|(_, k)| matches!(k, RowKey::Message(_) | RowKey::Local(_)))
            .map(|(i, _)| i);
        Some(first.unwrap_or(at))
    }

    /// The first-unread pill: shown while the first unread message is above the screen.
    pub(crate) fn top_pill(&mut self, cx: &mut Context<Self>) {
        let above_loaded = self.view.borrow().model().present.first_unread.is_some();
        let above_screen = self.first_unread_row().is_some_and(|at| {
            let position = self.frame.before.get() + at;
            self.list
                .read(cx)
                .rows_on_screen()
                .first()
                .is_some_and(|&top| position < top)
        });
        let above = above_loaded || above_screen;
        self.top
            .update(cx, |pill, cx| pill.set_unread_above(above, cx));
    }

    /// The top pill was pressed (or Enter or Space on it): the first unread message, where it
    /// is if its "New messages" divider is loaded; else once the page around it comes (G48).
    pub fn first_unread(&mut self, cx: &mut Context<Self>) {
        // A jump to a message on its way gives way: the page around the first unread replaces
        // its page, and when the first unread is loaded already, the store drops that page, so
        // it can't pull the list away when it comes late.
        let was_jumping = self.jumping.take().is_some();
        if self.divider.is_some() {
            if was_jumping {
                let channel = self.channel;
                self.session.update(cx, |s, cx| {
                    s.handle(Intent::StopJumping { channel }, cx);
                });
            }
            self.seeking = false;
            self.land_on_first_unread(cx);
            return;
        }
        let channel = self.channel;
        let outcome = self.session.update(cx, |s, cx| {
            s.handle(Intent::JumpToFirstUnread { channel }, cx)
        });
        // Nothing asked: nothing is unread here, unless its page is on its way already.
        self.seeking = self.seeking || outcome != Outcome::Unchanged;
    }

    /// After each sync, on the way to the first unread: once its page came (the divider is
    /// loaded), the list goes there; a page that couldn't be loaded is said.
    pub(crate) fn seek(&mut self, cx: &mut Context<Self>) {
        if !self.seeking {
            return;
        }
        if self.divider.is_some() {
            self.seeking = false;
            self.land_on_first_unread(cx);
            return;
        }
        let failed = self
            .session
            .read(cx)
            .messages()
            .window(self.channel)
            .and_then(|w| w.error())
            .is_some_and(|(page, _)| matches!(page, Page::AroundSeq(_)));
        if failed {
            self.seeking = false;
            self.say(words::FIRST_UNREAD_FAILED, cx);
        }
    }

    /// Selects the first message under the loaded "New messages" divider (the divider itself if
    /// none is loaded under it) with the jumped-to tint, and says it.
    fn land_on_first_unread(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.first_unread_row() else {
            return;
        };
        let (key, label) = {
            let view = self.view.borrow();
            let model = view.model();
            let key = model.keys.get(at).copied().unwrap_or(RowKey::NewMessages);
            let label = match key {
                RowKey::NewMessages => None,
                _ => model.rows.get(at).map(|r| r.a11y_label().to_owned()),
            };
            (key, label.unwrap_or_default())
        };
        self.show(key, false, cx);
        if let RowKey::Message(message) = key {
            self.landed = Some(message);
        }
        self.say(words::first_unread_spoken(&label), cx);
    }
}
