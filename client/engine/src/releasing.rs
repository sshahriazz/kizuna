//! The retry policy applied ([`crate::retry`], its book `retrying`): a
//! failure the policy retries is held, unanswered, and goes again under
//! its own id when due; what going too fast refused goes again oldest
//! first, one at a time, in its class's queue (your sends, or the rest:
//! the server limits them apart); your sends wait behind "Slow down",
//! behind their channel's slow mode, and behind an earlier failed send to
//! the same channel, and go in the order written; a preferences change a newer one carries is answered as that
//! one is; a set-state command goes again only while no newer one for the
//! same state was asked. Only the last answer reaches the stores and views.

use std::collections::BTreeSet;

use kizuna_client_core::backend::{BackendError, ChannelId, CommandId, Moment, Reply};
use kizuna_client_store::LocalId;

use crate::kinds::Latest;
use crate::retrying::{Carrier, Class, Waiting};
use crate::{Engine, Notice, Topic, requests};

impl Engine {
    /// Command `id` was answered with `result`: true if that isn't its
    /// answer now. It is held to go again; or, a preferences change a
    /// newer one carries, it is answered as that one is (now, if that one
    /// was answered already). A latest-wins command is held only while
    /// it is still the latest of its kind.
    pub(crate) fn held(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) -> bool {
        let Err(error) = result else {
            return false;
        };
        // Carried: whatever its own failure (`INTERNAL` too), its fields
        // went with the newer change, whose answer is its.
        match self.retrying.carrier(id).cloned() {
            Some(Carrier::By(_)) => {
                self.retrying.await_carrier(id, error.clone());
                return true;
            }
            Some(Carrier::Answered(answer)) => {
                self.answered(id, *answer, now);
                return true;
            }
            None => {}
        }
        if !self.retrying.goes_again(id, error) || self.retrying.superseded(id) {
            return false;
        }
        let current = self
            .retrying
            .latest(id)
            .is_none_or(|latest| self.is_latest(id, latest));
        current && self.retrying.hold(id, error, now)
    }

    /// Latest-wins command `id` is still the latest of its kind: sent
    /// again, it undoes nothing newer.
    fn is_latest(&self, id: CommandId, latest: Latest) -> bool {
        match latest {
            Latest::Subscriptions => {
                self.messages.subscribing() == Some(id) && !self.messages.wanted().is_empty()
            }
            Latest::Preferences => self.settings.is_latest_update(id),
            Latest::Presence => self.presences.subscribing() == Some(id),
            Latest::WorkspaceOrder => self.workspaces.is_latest_reorder(id),
        }
    }

    /// Lets go of what is due by `now`: held commands at their time; each
    /// class's queue going too fast made, oldest first, one at a time
    /// (your sends' once "Slow down" is over); your sends no longer held
    /// back.
    pub(crate) fn release(&mut self, now: Moment) {
        for id in self.retrying.due(now) {
            self.go_again(id, now);
        }
        for class in [Class::Sends, Class::Other] {
            if self.retrying.lane_moving(class) || !self.queue_open(class, now) {
                continue;
            }
            while let Some((id, due)) = self.retrying.oldest_limited(class) {
                if due > now {
                    break;
                }
                if self.go_again(id, now) {
                    self.retrying.lane_went(id);
                    break;
                }
            }
        }
        self.release_waiting(now);
    }

    /// `class`'s queue may let one go at `now`: your sends' not while
    /// "Slow down" is on; the rest's at each one's own wait.
    fn queue_open(&self, class: Class, now: Moment) -> bool {
        class == Class::Other || self.slow_down(now).is_none()
    }

    /// When the next held command may go: one not in a queue at its time;
    /// each queue's oldest at its time (your sends' once "Slow down" is
    /// over), never while one of it is on its way (its answer wakes it);
    /// a send waiting for its channel's slow mode as it ends.
    pub(crate) fn next_release(&self) -> Option<Moment> {
        let queue = |class: Class| {
            if self.retrying.lane_moving(class) {
                return None;
            }
            let (_, due) = self.retrying.oldest_limited(class)?;
            Some(match (class, self.slow_until) {
                (Class::Sends, Some(until)) => due.max(until),
                _ => due,
            })
        };
        let slow_mode = self
            .retrying
            .waiting_channels()
            .filter_map(|channel| self.messages.slow_mode_ends(channel))
            .min();
        [
            self.retrying.next_due(),
            queue(Class::Sends),
            queue(Class::Other),
            slow_mode,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Held command `id` goes again now, under its id; a latest-wins one
    /// no longer the latest, or a set-state one a newer command for the
    /// same state superseded, is answered with its last failure instead.
    /// True if it went.
    fn go_again(&mut self, id: CommandId, now: Moment) -> bool {
        let command = match self.retrying.latest(id) {
            _ if self.retrying.superseded(id) => None,
            Some(latest) if !self.is_latest(id, latest) => None,
            // The whole set, as wanted now.
            Some(Latest::Subscriptions) => Some(requests::subscribe(self.messages.wanted())),
            Some(Latest::Presence) => {
                Some(requests::subscribe_presence(self.presences.subscribed()))
            }
            Some(Latest::Preferences | Latest::WorkspaceOrder) | None => {
                self.retrying.command(id).cloned()
            }
        };
        let Some(command) = command else {
            if let Some(error) = self.retrying.last_failure(id) {
                self.answered(id, Err(error), now);
            }
            return false;
        };
        self.retrying.went_again(id, command.clone());
        self.backend.resend(id, command, now);
        true
    }

    /// Your send to `channel` must wait now (`Some`: whether it waits for
    /// "Slow down"), or may go (`None`). The channel's slow mode holds
    /// only it.
    pub(crate) fn send_waits(&self, channel: ChannelId, now: Moment) -> Option<bool> {
        let behind_limit = self.slow_down(now).is_some() || self.retrying.lane_busy(Class::Sends);
        (behind_limit || self.slow_mode_holds(channel, now) || self.retrying.channel_held(channel))
            .then_some(behind_limit)
    }

    /// `channel`'s slow mode holds your sends to it at `now`.
    fn slow_mode_holds(&self, channel: ChannelId, now: Moment) -> bool {
        self.messages.slow_mode_remaining(channel, now).is_some()
    }

    /// Your send `local` to `channel` waits to go (`command`: Retry by
    /// hand, under the id it went as). Unsent work, so it counts as
    /// unanswered ([`crate::Topic::Outbox`]).
    pub(crate) fn wait_send(
        &mut self,
        local: LocalId,
        channel: ChannelId,
        command: Option<CommandId>,
        behind_limit: bool,
    ) {
        self.retrying.wait_send(Waiting {
            local,
            channel,
            command,
            behind_limit,
        });
        self.topics.mark(Topic::Outbox);
    }

    /// Your sends that may go now, in the order written: not while one
    /// before them to the same channel failed or still waits, nor while
    /// its slow mode runs; those waiting for "Slow down" one at a time,
    /// once its queue is empty.
    ///
    /// The order kept is the order of what hasn't gone yet. Two cases it
    /// can't keep: a later send already on its way when an earlier one to
    /// the channel fails (it can't be called back), and Retry by hand of
    /// a send given up on (the ones after it went meanwhile).
    fn release_waiting(&mut self, now: Moment) {
        let mut queue_open = !self.retrying.lane_moving(Class::Sends)
            && !self.retrying.any_limited(Class::Sends)
            && self.slow_down(now).is_none();
        let mut stuck: BTreeSet<ChannelId> = BTreeSet::new();
        let mut still = Vec::new();
        for w in self.retrying.take_waiting() {
            let held_back = stuck.contains(&w.channel)
                || self.retrying.channel_failed(w.channel)
                || self.slow_mode_holds(w.channel, now)
                || (w.behind_limit && !queue_open);
            if held_back {
                stuck.insert(w.channel);
                still.push(w);
                continue;
            }
            // Gone (signed out meanwhile): nothing to send.
            let Some(o) = self.messages.outgoing_message(w.local) else {
                self.topics.mark(Topic::Outbox);
                continue;
            };
            let command =
                requests::send_message(o.channel, o.body.text().to_owned(), o.options.clone());
            let id = match w.command {
                Some(id) => {
                    self.resend(id, command, now);
                    id
                }
                None => {
                    // Under the key it was kept with, if any (O4).
                    let id = self.send_unsent(w.local, command, now);
                    self.messages.sent_as(w.local, id);
                    id
                }
            };
            if w.behind_limit {
                self.retrying.lane_went(id);
                queue_open = false;
            }
        }
        self.retrying.put_back(still);
    }

    /// Sends `command` again as command `id` (Retry by hand, after its
    /// failure was the answer): kept again, its failures counted afresh.
    pub(crate) fn resend(
        &mut self,
        id: CommandId,
        command: kizuna_client_core::backend::Command,
        now: Moment,
    ) {
        self.retrying.sent(id, command.clone());
        self.backend.resend(id, command, now);
        self.unanswered_now(id);
    }

    /// Nothing goes again for the person who was signed in: the commands
    /// held are answered now with why they last failed (the stores were
    /// cleared; a view waiting on one hears it), those on their way are
    /// answered as they come, without retries, and sends waiting are gone
    /// with the store's outbox.
    pub(crate) fn stop_retrying(&mut self) {
        if self.retrying.sends_waiting() > 0 {
            self.topics.mark(Topic::Outbox);
        }
        for (id, error) in self.retrying.clear() {
            let was_pending = self.pending.remove(&id);
            if self.queued.remove(&id) || was_pending {
                self.topics.mark(Topic::Outbox);
            }
            self.notices.push(Notice::Replied(id, Err(error)));
        }
    }
}
