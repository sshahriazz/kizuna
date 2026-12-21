//! The channel and DM rows' marks over time (docs/04 §9.5 "Channel row states", "DM rows"):
//! the list models read the mutes in force at the minute they were built for, so when a timed
//! mute ends the sidebar moves that minute on, and the row loses its muted look then (not at
//! its next redraw).

use gpui::Context;
use kizuna_client_view::{ChannelListArgs, Window as RowWindow};
use kizuna_feature_messaging::Clock;
use kizuna_session::WorkspaceId;

use super::{Sidebar, channels, dms};
use crate::shell::wake;

/// The channel list's args for `workspace`, now.
pub(super) fn args(workspace: WorkspaceId, cx: &Context<Sidebar>) -> ChannelListArgs {
    ChannelListArgs {
        workspace,
        window: RowWindow::top(RowWindow::MAX_ROWS),
        now: Clock::current(cx).minute(),
    }
}

impl Sidebar {
    /// Wakes when the first timed mute in force ends (the model says when), to build the rows
    /// again at that minute.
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
        wake::follow(&mut self.mute_wake, ends, Self::minute_moved, cx);
    }

    /// A timed mute ended: the rows are built for this minute.
    fn minute_moved(&mut self, cx: &mut Context<Self>) {
        self.mute_wake = None;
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
