//! The DM list's muted rows over time (docs/04 §9.5 "DM rows"): the model reads the mutes in
//! force at the minute it was built for, so when a timed mute ends the screen moves that minute
//! on, and the row loses its muted look then (not at its next redraw).

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, Task};
use kizuna_client_view::channel::Minute;

use crate::list_screen::{DmListScreen, feed};

/// Now, as Unix ms (the app's clock, so tests can set it).
pub type WallClock = Rc<dyn Fn(&App) -> i64>;

/// A wake at a time (Unix ms), kept while it is the one wanted.
pub(crate) type Wake = Option<(i64, Task<()>)>;

/// The minute it is now, by `wall`.
pub(crate) fn minute(wall: &WallClock, cx: &App) -> Minute {
    Minute::of_unix_ms(wall(cx))
}

impl DmListScreen {
    /// Wakes when the first timed mute in force ends (the model says when), to build the rows
    /// again at that minute. Cheap when nothing changed: called as it draws.
    pub(crate) fn follow_mutes(&mut self, cx: &mut Context<Self>) {
        let ends = self.feed.model().mute_ends_ms;
        if self.mute_wake.as_ref().map(|(at, _)| *at) == ends {
            return;
        }
        let now_ms = (self.wall)(cx);
        self.mute_wake = ends.map(|at| {
            let wait = u64::try_from(at.saturating_sub(now_ms)).unwrap_or(0);
            let task = cx.spawn(async move |screen, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                let _ = screen.update(cx, |screen, cx| screen.minute_moved(cx));
            });
            (at, task)
        });
    }

    /// A timed mute ended: the rows are built for this minute.
    fn minute_moved(&mut self, cx: &mut Context<Self>) {
        self.mute_wake = None;
        self.args.now = minute(&self.wall, cx);
        self.feed.set_args(self.args.clone(), feed, cx);
        cx.notify();
    }
}
