//! Keeping the inbox in step: the minute turns the rows' "4 min ago" each minute, and older
//! notifications are asked for a page at a time ([`crate::list`] says when).

use std::time::Duration;

use gpui::{Context, Task};
use kizuna_client_engine::ReadStateIntent;
use kizuna_session::Intent;

use crate::clock::Clock;
use crate::screen::{InboxScreen, feed};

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
                    let clock = Clock::current(cx);
                    args.now = clock.minute();
                    args.calendar = clock.calendar().clone();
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
        self.intent(
            Intent::ReadState(ReadStateIntent::FetchMoreNotifications),
            cx,
        );
    }
}
