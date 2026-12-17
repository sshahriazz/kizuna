//! Keeping the inbox in step: the minute turns the rows' "4 min ago" each minute; the list
//! nearing its end asks for the next page (once per page, never past the model's window); the
//! row the keyboard moves to is scrolled into view.

use std::time::Duration;

use gpui::{Context, Pixels, Task, Window};
use kizuna_client_engine::ReadStateIntent;
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::inbox::{InboxModel, InboxState};
use kizuna_session::{Feed, Intent};

use crate::clock::Clock;
use crate::screen::InboxScreen;

fn feed(screen: &mut InboxScreen) -> &mut Feed<InboxModel> {
    &mut screen.feed
}

impl InboxScreen {
    /// Turns the model's minute as each minute starts.
    pub(crate) fn minutes(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |screen, cx| {
            loop {
                let wait = cx.update(|cx| Clock::current(cx).until_next_minute());
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                let turned = screen.update(cx, |screen, cx| {
                    let mut args = screen.feed.memo().args().clone();
                    args.now = Clock::current(cx).minute();
                    screen.feed.set_args(args, feed, cx);
                });
                if turned.is_err() {
                    return;
                }
            }
        })
    }

    /// The next page, if there is one.
    pub(crate) fn more(&mut self, cx: &mut Context<Self>) {
        self.asked_at = Some(self.feed.model().rows.total);
        self.intent(
            Intent::ReadState(ReadStateIntent::FetchMoreNotifications),
            cx,
        );
    }

    /// Asks for the next page when the list shows its last screenful (or doesn't fill one):
    /// once per page, not while one is on its way or failed, and not past the rows the model
    /// carries (`Window::MAX_ROWS`; the virtual list lifts that, F-S10).
    pub(crate) fn near_end(&mut self, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let total = model.rows.total;
        let wanted = model.state == InboxState::Ready
            && model.more
            && !model.loading_more
            && model.error.is_none()
            && total < ListWindow::MAX_ROWS
            && self.asked_at != Some(total);
        if !wanted {
            return;
        }
        let viewport = self.scroll.bounds().size.height;
        if viewport <= Pixels::ZERO {
            // Not laid out yet.
            return;
        }
        let left = self.scroll.max_offset().y + self.scroll.offset().y;
        if left <= viewport {
            // Asked once for this page, after this frame (never inside a draw).
            self.asked_at = Some(total);
            let screen = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = screen.update(cx, |screen, cx| screen.more(cx));
            });
        }
    }

    /// Scrolls the row the keyboard moved to into view.
    pub(crate) fn follow_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        let focused = self.list.read(cx).focused(window);
        if let Some(index) = focused
            && focused != self.shown_focus
        {
            self.scroll.scroll_to_item(index);
        }
        self.shown_focus = focused;
    }
}
