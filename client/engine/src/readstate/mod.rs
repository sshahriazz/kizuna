//! Read state (C23): marking read, where each conversation is read up to
//! and its mentions, the "New messages" divider; the inbox and the alerts
//! that may post an OS notification; the notification preferences. The
//! intents, and what the backend's events do to the read state and
//! notification stores.

mod reads;
mod threads;

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, Moment, NotificationKind, NotificationPrefs,
    NotificationTarget, NotificationsQuery, Push, ReadStatePush, ReadStateReply, Refusal, Reply,
};
use kizuna_client_store::{Notifications, NotificationsChanged};

use crate::requests::readstate as requests;
use crate::{Engine, Outcome, Topic};

/// What the person (or the app) wants of read state (C23). Marks show at
/// once and go together a moment later; the rest goes now, and the stores
/// keep what it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadStateIntent {
    /// `channel` (a channel, DM or thread) read up to `seq` here (scrolled
    /// to it, opened at the bottom, Mark as read): shows at once, forward
    /// only, and goes with every mark made meanwhile
    /// ([`kizuna_client_store::MARK_AFTER`] later).
    MarkRead { channel: ChannelId, seq: u64 },
    /// Where every conversation is read up to; from then on fetched again
    /// on every signed-in connection not resumed.
    FetchReadStates,
    /// The conversation open now (`None`: none): its "New messages"
    /// divider is placed where it was read up to, until it is left. Send
    /// it before marking the conversation read.
    Viewing { channel: Option<ChannelId> },
    /// The inbox's first page of `kind`'s tab (`None`: every kind); from
    /// then on fetched again on every signed-in connection not resumed.
    FetchNotifications { kind: Option<NotificationKind> },
    /// The inbox's next page; unchanged if there is no more.
    FetchMoreNotifications,
    /// Notifications read or unread, checked by the contract's rules
    /// ([`Outcome::Refused`] if broken); the inbox has it once answered.
    SetNotificationsRead {
        target: NotificationTarget,
        read: bool,
    },
    /// The notification preferences; from then on fetched again on every
    /// signed-in connection.
    FetchNotificationPrefs,
    /// Mute, unmute, set levels, the schedule or the digest, checked by
    /// the contract's rules; applied once answered.
    SetNotificationPrefs { prefs: NotificationPrefs },
}

/// Checked here and refused: `why`, the contract's words.
fn refused(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.to_owned()))
}

impl Engine {
    /// [`crate::Intent::ReadState`].
    pub(crate) fn readstate(&mut self, intent: ReadStateIntent, now: Moment) -> Outcome {
        use ReadStateIntent as I;
        match intent {
            I::MarkRead { channel, seq } => {
                let moved = self.read_states.mark(channel, seq, now);
                if moved {
                    self.topics.mark(Topic::ReadStates);
                }
                crate::done(moved)
            }
            I::FetchReadStates => Outcome::Sent(self.fetch_read_states(now)),
            I::Viewing { channel } => {
                let head = channel
                    .and_then(|c| self.messages.head(c))
                    .map(|h| h.last_message_seq);
                let changed = self.read_states.viewing(channel, head);
                if changed {
                    self.topics.mark(Topic::ReadStates);
                }
                crate::done(changed)
            }
            I::FetchNotifications { kind } => {
                Outcome::Sent(self.fetch_notifications(Notifications::first_page(kind), now))
            }
            I::FetchMoreNotifications => match self.notifications.next_page() {
                Some(query) => Outcome::Sent(self.fetch_notifications(query, now)),
                None => Outcome::Unchanged,
            },
            I::SetNotificationsRead { target, read } => match target.check() {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::set_notifications_read(target, read), now),
            },
            I::FetchNotificationPrefs => Outcome::Sent(self.fetch_notification_prefs(now)),
            I::SetNotificationPrefs { prefs } => match prefs.check() {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::set_notification_prefs(prefs), now),
            },
        }
    }

    /// Sends `readstate.fetch_read_states`; its id.
    fn fetch_read_states(&mut self, now: Moment) -> CommandId {
        let id = self.send(requests::fetch_read_states(), now);
        if self.read_states.asked(id) {
            self.topics.mark(Topic::ReadStates);
        }
        id
    }

    /// Sends `readstate.fetch_notifications` for the inbox's page `query`;
    /// its id.
    fn fetch_notifications(&mut self, query: NotificationsQuery, now: Moment) -> CommandId {
        let id = self.send(requests::fetch_notifications(query), now);
        let before = self.notifications.clone();
        self.notifications.asked(id, &query);
        if self.notifications != before {
            self.topics.mark(Topic::Inbox);
        }
        id
    }

    /// Sends `readstate.fetch_notification_prefs`; its id.
    fn fetch_notification_prefs(&mut self, now: Moment) -> CommandId {
        let id = self.send(requests::fetch_notification_prefs(), now);
        if self.notifications.asked_prefs(id) {
            self.topics.mark(Topic::NotificationPrefs);
        }
        id
    }

    /// Sends `messaging.fetch_channel_deltas` for the heads of those of
    /// `channels` not known yet (C22's command, heads only).
    fn fetch_heads(&mut self, channels: impl IntoIterator<Item = ChannelId>, now: Moment) {
        for cursors in self.messages.missing_heads(channels) {
            let id = self.send(crate::requests::channel_deltas(cursors.clone()), now);
            self.messages.asked_heads(id, &cursors);
        }
    }

    /// The marks due by `now` go, at most the contract's limit a command;
    /// with nobody signed in to a server they are dropped.
    pub(crate) fn send_marks(&mut self, now: Moment) {
        let batches = self.read_states.take_due(now);
        if self.live && self.account.is_none() {
            return;
        }
        for marks in batches {
            self.send(requests::mark_read(marks), now);
        }
    }

    /// Command `id`'s answer, for the read state and notification stores;
    /// every conversation's state come, the heads not known yet are asked
    /// for (unread needs each one's newest message).
    pub(crate) fn readstate_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) {
        if self.read_states.replied(id, result) {
            self.topics.mark(Topic::ReadStates);
        }
        if let Ok(Reply::ReadState(ReadStateReply::ReadStates(states))) = result {
            self.fetch_heads(states.iter().map(|s| s.channel), now);
        }
        // Who mentioned, replied or reacted: their names are asked for (S10).
        if let Ok(Reply::ReadState(ReadStateReply::Notifications(page))) = result {
            for n in &page.notifications {
                self.people.want(n.actor);
            }
        }
        let changed = self.notifications.replied(id, result);
        self.notifications_changed(changed);
    }

    /// Something the server pushed, for the read state and notification
    /// stores; an alert is a notice ([`crate::Notice::Alerted`]; held
    /// while a resume's replay is applied, `resume`).
    pub(crate) fn readstate_pushed(&mut self, push: &Push) {
        if self.read_states.pushed(push) {
            self.topics.mark(Topic::ReadStates);
        }
        let changed = self.notifications.pushed(push);
        self.notifications_changed(changed);
        match push {
            Push::ReadState(ReadStatePush::NotificationCreated(n)) => self.people.want(n.actor),
            Push::ReadState(ReadStatePush::Alert(alert)) => {
                if let Some(actor) = alert.actor {
                    self.people.want(actor);
                }
                if let Some(channel) = alert.channel {
                    self.want_thread(alert.workspace, channel);
                }
                self.alerted(alert);
            }
            _ => {}
        }
    }

    fn notifications_changed(&mut self, changed: NotificationsChanged) {
        if changed.inbox {
            self.topics.mark(Topic::Inbox);
        }
        if changed.prefs {
            self.topics.mark(Topic::NotificationPrefs);
        }
    }

    /// A signed-in connection opened: what was asked for starts from the
    /// server's again (the inbox from its tab's first page).
    pub(crate) fn readstate_welcomed(&mut self, now: Moment) {
        if self.read_states.wanted() {
            self.fetch_read_states(now);
        }
        if self.notifications.wanted() {
            let tab = self.notifications.tab();
            self.fetch_notifications(Notifications::first_page(tab), now);
        }
        if self.notifications.prefs_wanted() {
            self.fetch_notification_prefs(now);
        }
    }

    /// Forgets read state, the inbox and the preferences (someone else, or
    /// nobody, is signed in).
    pub(crate) fn forget_readstate(&mut self) {
        if *self.read_states() != Default::default() {
            self.read_states.clear();
            self.topics.mark(Topic::ReadStates);
        }
        let changed = self.notifications.clear();
        self.notifications_changed(changed);
    }
}
