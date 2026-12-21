//! The channel and DM rows' marks over time (docs/04 §9.5 "Channel row states", "DM rows"):
//! the list models read the mutes in force at the minute they were built for and say when
//! that next changes (the start of the minute after a timed mute ends); the sidebar wakes then
//! and moves the minute on, so the row loses its muted look on time (not at its next redraw).

use gpui::Context;
use kizuna_client_view::{ChannelListArgs, Window as RowWindow};
use kizuna_feature_messaging::Clock;
use kizuna_session::WorkspaceId;

use super::{Sidebar, channels, dms};

/// The channel list's args for `workspace`, now, its rows `window`.
pub(super) fn args(
    workspace: WorkspaceId,
    window: RowWindow,
    cx: &Context<Sidebar>,
) -> ChannelListArgs {
    ChannelListArgs {
        workspace,
        window,
        now: Clock::current(cx).minute(),
    }
}

impl Sidebar {
    /// Wakes when the first timed mute in force stops counting (the models say when), to build
    /// the rows again at that minute.
    pub(super) fn follow_mutes(&mut self, cx: &mut Context<Self>) {
        let channel_ends = self
            .channels
            .as_ref()
            .and_then(|feed| feed.model().mute_ends_ms);
        // The two lists read the same mutes; the first end of either.
        let ends = channel_ends
            .into_iter()
            .chain(self.dms.model().mute_ends_ms)
            .min();
        let now_ms = Clock::current(cx).now_ms();
        self.mute_wake.follow(ends, now_ms, Self::minute_moved, cx);
    }

    /// A timed mute ended: the rows are built for this minute.
    fn minute_moved(&mut self, cx: &mut Context<Self>) {
        self.mute_wake.woke();
        let now = Clock::current(cx).minute();
        let mut dm_args = self.dms.memo().args().clone();
        dm_args.now = now;
        self.dms.set_args(dm_args, dms, cx);
        if let Some(feed) = &mut self.channels {
            let mut args = *feed.memo().args();
            args.now = now;
            feed.set_args(args, channels, cx);
        }
        cx.notify();
    }
}
