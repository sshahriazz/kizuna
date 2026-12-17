//! What views read of read state and notifications (C23), each named with
//! the [`crate::Topic`]s that say it changed: the stores, and the derived
//! values that need more than one of them.

use std::collections::HashSet;

use kizuna_client_core::backend::{
    Alert, ChannelId, FollowedThread, LocalTime, Presence, WorkspaceId,
};
use kizuna_client_store::{AlertContext, Notifications, ReadStates};

use crate::Engine;

impl Engine {
    /// Where each conversation is read up to, its mentions and the "New
    /// messages" divider, with loading and failure
    /// ([`crate::Topic::ReadStates`]).
    #[must_use]
    pub fn read_states(&self) -> &ReadStates {
        &self.read_states
    }

    /// The inbox ([`crate::Topic::Inbox`]) and the notification
    /// preferences ([`crate::Topic::NotificationPrefs`]), with loading and
    /// failure.
    #[must_use]
    pub fn notifications(&self) -> &Notifications {
        &self.notifications
    }

    /// `channel_unread` for `channel`, by its head as known
    /// ([`crate::Topic::ReadStates`], [`crate::Topic::Head`]).
    #[must_use]
    pub fn channel_unread(&self, channel: ChannelId) -> bool {
        self.read_states
            .channel_unread(channel, self.messages.head(channel))
    }

    /// `workspace_unread` for `workspace` at `now_ms` (Unix ms): one of its
    /// channels unread and not muted; its threads don't count (the
    /// workspace's channel list when known, else the threads known)
    /// ([`crate::Topic::ReadStates`], [`crate::Topic::Head`],
    /// [`crate::Topic::NotificationPrefs`], [`crate::Topic::Channels`]).
    #[must_use]
    pub fn workspace_unread(&self, workspace: WorkspaceId, now_ms: i64) -> bool {
        let listed: Option<HashSet<ChannelId>> = self
            .channels
            .get(workspace)
            .map(|w| w.channels.iter().map(|c| c.id).collect());
        let threads: HashSet<ChannelId> =
            self.threads.inbox().iter().map(|t| t.thread.id).collect();
        let counts = |c: ChannelId| {
            let channel = listed
                .as_ref()
                .map_or(!threads.contains(&c), |l| l.contains(&c));
            channel && !self.notifications.channel_muted(c, Some(workspace), now_ms)
        };
        let newest = |c: ChannelId| self.messages.head(c).map(|h| h.last_message_seq);
        self.read_states.workspace_unread(workspace, counts, newest)
    }

    /// `followed_threads_unread_count`: the server's count, with the reads
    /// and replies known since ([`crate::Topic::Threads`],
    /// [`crate::Topic::ReadStates`], [`crate::Topic::Head`]).
    #[must_use]
    pub fn followed_threads_unread_count(&self) -> u32 {
        let newest = |c: ChannelId| self.messages.head(c).map(|h| h.last_message_seq);
        self.read_states
            .followed_threads_unread_count(&self.threads, newest)
    }

    /// Whether the threads inbox's `row` has new replies, with the reads
    /// and replies known since it was listed ([`crate::Topic::Threads`],
    /// [`crate::Topic::ReadStates`], [`crate::Topic::Head`]).
    #[must_use]
    pub fn followed_thread_unread(&self, row: &FollowedThread) -> bool {
        let newest = |c: ChannelId| self.messages.head(c).map(|h| h.last_message_seq);
        self.read_states.followed_thread_unread(row, newest)
    }

    /// The person's own presence, if known ([`crate::Topic::Presence`]).
    fn my_presence(&self) -> Option<&Presence> {
        self.me_id().and_then(|me| self.presences.get(me))
    }

    /// `dnd_active` at `now_ms` (Unix ms; `local`: now in the schedule's
    /// time zone, when the host can read it)
    /// ([`crate::Topic::Presence`], [`crate::Topic::NotificationPrefs`]).
    #[must_use]
    pub fn dnd_active(&self, now_ms: i64, local: Option<LocalTime>) -> bool {
        self.notifications
            .dnd_active(self.my_presence(), now_ms, local)
    }

    /// `should_notify` for `alert` ([`crate::Notice::Alerted`]): post an OS
    /// notification unless this device's desktop notifications are off
    /// (`desktop`), its conversation is open and `focused` (the main pane's
    /// or a thread's beside it), it is muted
    /// now, or do not disturb holds it.
    #[must_use]
    pub fn should_notify(
        &self,
        alert: &Alert,
        focused: &[ChannelId],
        desktop: bool,
        now_ms: i64,
        local: Option<LocalTime>,
    ) -> bool {
        let here = AlertContext {
            focused,
            desktop,
            presence: self.my_presence(),
            now_ms,
            local,
        };
        self.notifications.should_notify(alert, &here)
    }
}
