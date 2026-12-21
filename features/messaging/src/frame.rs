//! After each frame the list draws, the screen looks at where the list now is:
//!
//! - **The model's window** (at most `Window::MAX_ROWS` rows built) follows the reader: centred
//!   on the rows on screen, it moves once they come within a quarter of the window of its edge,
//!   so the list's overdraw never reaches past it. A row drawn outside it anyway (a long jump)
//!   is drawn at the list's row estimate, not 0 px, and laid out again once the window is there.
//! - **The first-unread pill** shows while the first unread message is above the screen: above
//!   the loaded rows (the model says so), or its "New messages" divider above the first row on
//!   screen.
//! - **Jumping to the first unread** that isn't loaded goes to the oldest loaded row (loading
//!   older ones) and on, page by page, until the divider is loaded, then shows it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use gpui::{Context, Pixels};
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::channel::{ChannelRow, Edge, RowKey};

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

    /// The first-unread pill: shown while the first unread message is above the screen.
    pub(crate) fn top_pill(&mut self, cx: &mut Context<Self>) {
        let above_loaded = self.view.borrow().model().present.first_unread.is_some();
        let above_screen = self.divider.is_some_and(|at| {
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

    /// The top pill was pressed: the "New messages" divider if it is loaded, else the oldest
    /// loaded row (nearing it loads older ones), going on as they load until the reader moves
    /// the list or leaves the channel.
    pub fn first_unread(&mut self, cx: &mut Context<Self>) {
        self.seeking = true;
        self.seek(cx);
    }

    /// One step towards the first unread message (after the pill's press, and as older pages
    /// load): the divider once it is loaded; else the oldest loaded row, while there are older
    /// ones to load.
    pub(crate) fn seek(&mut self, cx: &mut Context<Self>) {
        if !self.seeking {
            return;
        }
        if self.divider.is_some() {
            self.seeking = false;
            self.show(RowKey::NewMessages, cx);
            return;
        }
        let top = {
            let view = self.view.borrow();
            match view.model().rows.get(0) {
                Some(ChannelRow::Top(top)) => Some(top.edge),
                _ => None,
            }
        };
        if matches!(top, Some(Edge::Start | Edge::Failed)) {
            // Nothing older to load (or it failed): the oldest row is as far as it goes.
            self.seeking = false;
        }
        let oldest = self.frame.before.get();
        self.list.update(cx, |list, cx| list.select(oldest, cx));
    }
}
