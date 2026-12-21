//! The retry policy's book ([`crate::retry`]): every command on its way
//! is kept until answered, so a failure the policy retries can go again
//! under its own id; with the queues going too fast makes (one per class
//! the server limits apart: your sends, and the rest), your sends that
//! wait to go, and the preferences changes a newer one carries. The
//! decisions that need the stores are the engine's (`releasing`).

use std::collections::BTreeMap;

use kizuna_client_core::backend::{BackendError, ChannelId, Command, CommandId, Moment, Reply};
use kizuna_client_store::LocalId;

use crate::kinds::{self, Latest, Target};
use crate::retry::{self, Kind};

/// The classes the server limits apart: going too fast at one doesn't
/// hold the other back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// Your messages: "Slow down" and its countdown are theirs.
    Sends,
    /// Everything else (fetches, mostly in the background): a refusal
    /// waits quietly.
    Other,
}

/// What became of the newer change carrying an older one's fields.
#[derive(Debug, Clone)]
pub(crate) enum Carrier {
    /// It is on its way.
    By(CommandId),
    /// It was answered so: the older one's answer, if its own fails
    /// (boxed: an answer is large, an id small).
    Answered(Box<Result<Reply, BackendError>>),
}

/// A command on its way, kept to send again.
#[derive(Debug)]
struct Kept {
    command: Command,
    kind: Kind,
    latest: Option<Latest>,
    /// The state it sets, if a newer command could undo it.
    target: Option<Target>,
    /// A newer command for the same state was asked since: it never goes
    /// again (it would undo that one).
    superseded: bool,
    /// The channel, if it is one of your sends.
    channel: Option<ChannelId>,
    /// Failures without a wait the server named (they count against
    /// [`retry::RETRIES`]).
    unnamed: u32,
    /// When it first failed (the hold's limit runs from then).
    first_failed: Option<Moment>,
    /// Waiting to go again; `None` while on its way.
    held: Option<Held>,
}

/// Why and until when a failed command waits.
#[derive(Debug)]
struct Held {
    due: Moment,
    /// Its answer if it is given up on.
    error: BackendError,
    /// Refused for going too fast: it goes again in the queue "Slow down"
    /// makes, one at a time.
    limited: bool,
}

/// One of your sends not sent yet (or, after Retry by hand, not sent
/// again yet).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Waiting {
    pub(crate) local: LocalId,
    pub(crate) channel: ChannelId,
    /// Retry by hand: the id it went as before (it goes again under it).
    pub(crate) command: Option<CommandId>,
    /// Written while "Slow down" was on: it goes in its queue.
    pub(crate) behind_limit: bool,
}

/// The commands on their way, by id; the queues going too fast makes;
/// your sends waiting to go, in the order written; the changes carried.
#[derive(Debug, Default)]
pub(crate) struct Retrying {
    kept: BTreeMap<CommandId, Kept>,
    /// The command of each queue last let go: the next goes once it is
    /// answered.
    send_lane: Option<CommandId>,
    other_lane: Option<CommandId>,
    waiting: Vec<Waiting>,
    /// Preferences changes a newer one carries (it went with their
    /// fields), by the older one's id.
    carried: BTreeMap<CommandId, Carrier>,
    /// Carried ones whose own failure came: their answer is their
    /// carrier's (the failure, if they are forgotten first).
    awaiting: BTreeMap<CommandId, BackendError>,
    /// Your sends that landed by their own message (O7) while on their
    /// way, with their channel: their answer, when it comes, is nobody's
    /// but the channel's slow mode.
    landed: BTreeMap<CommandId, ChannelId>,
}

impl Retrying {
    /// Command `id` went (again, after Retry by hand: its failures start
    /// over).
    /// A command kept for the same state as it is superseded.
    pub(crate) fn sent(&mut self, id: CommandId, command: Command) {
        let target = kinds::target(&command);
        if let Some(target) = &target {
            for (_, older) in self.kept.iter_mut().filter(|(k, _)| **k != id) {
                if older
                    .target
                    .as_ref()
                    .is_some_and(|older| target.supersedes(older))
                {
                    older.superseded = true;
                }
            }
        }
        let kept = Kept {
            kind: kinds::kind(&command),
            latest: kinds::latest(&command),
            target,
            superseded: false,
            channel: kinds::sends_to(&command),
            command,
            unnamed: 0,
            first_failed: None,
            held: None,
        };
        self.kept.insert(id, kept);
    }

    /// Which class command `id` is in (`None`: not kept).
    pub(crate) fn class(&self, id: CommandId) -> Option<Class> {
        self.kept.get(&id).map(class_of)
    }

    /// Command `id` is one of your sends.
    pub(crate) fn is_send(&self, id: CommandId) -> bool {
        self.class(id) == Some(Class::Sends)
    }

    /// Kept command `id` failing with `error` would go again (its kind
    /// allows it), hold or no hold.
    pub(crate) fn goes_again(&self, id: CommandId, error: &BackendError) -> bool {
        self.kept
            .get(&id)
            .is_some_and(|k| retry::policy(error).again.allows(k.kind))
    }

    /// A newer command for the same state as command `id` was asked since
    /// it went: sent again, it would undo that one.
    pub(crate) fn superseded(&self, id: CommandId) -> bool {
        self.kept.get(&id).is_some_and(|k| k.superseded)
    }

    /// Which latest-wins command `id` is, if it is one.
    pub(crate) fn latest(&self, id: CommandId) -> Option<Latest> {
        self.kept.get(&id).and_then(|k| k.latest)
    }

    /// Command `id` as it last went.
    pub(crate) fn command(&self, id: CommandId) -> Option<&Command> {
        self.kept.get(&id).map(|k| &k.command)
    }

    /// Command `id` failed with `error` at `now`: held to go again, if the
    /// policy says so for its kind and its hold hasn't run out; true if
    /// held, false if `error` is its answer.
    pub(crate) fn hold(&mut self, id: CommandId, error: &BackendError, now: Moment) -> bool {
        let Some(kept) = self.kept.get_mut(&id) else {
            return false;
        };
        let named = retry::named_wait(error).is_some();
        let unnamed = kept.unnamed + u32::from(!named);
        let first = kept.first_failed.unwrap_or(now);
        let Some(wait) = retry::wait(error, kept.kind, unnamed, now - first) else {
            return false;
        };
        kept.unnamed = unnamed;
        kept.first_failed = Some(first);
        kept.held = Some(Held {
            due: now + wait,
            error: error.clone(),
            // Slow mode: its channel's wait, not the queue's.
            limited: error.is_rate_limited() && !error.is_slowed(),
        });
        true
    }

    /// Command `id` was answered with `result` (its answer goes to the
    /// stores): no longer kept. The changes it carried whose own failure
    /// came are answered the same (returned); those still on their way
    /// keep `result`, for if theirs fails. A change that landed settles
    /// every older carried one, whoever carries it now: each went in it
    /// (as the settings store confirms them, `Settings::replied`).
    pub(crate) fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Vec<CommandId> {
        let landed = result.is_ok()
            && self
                .kept
                .get(&id)
                .is_some_and(|k| k.latest == Some(Latest::Preferences));
        self.kept.remove(&id);
        self.lane_answered(id);
        self.carried.remove(&id);
        self.awaiting.remove(&id);
        let mut now = Vec::new();
        for (older, carrier) in &mut self.carried {
            let settled = match carrier {
                Carrier::By(by) => *by == id || (landed && *older < id),
                Carrier::Answered(_) => false,
            };
            if !settled {
                continue;
            }
            if self.awaiting.contains_key(older) {
                now.push(*older);
            } else {
                *carrier = Carrier::Answered(Box::new(result.clone()));
            }
        }
        for older in &now {
            self.carried.remove(older);
        }
        now
    }

    /// Change `newer` went with the fields of `folded` (the older changes
    /// not confirmed then): it carries those still unanswered. Those held
    /// stop waiting to go again; their answer is its. One already settled
    /// by a change that landed keeps that answer.
    pub(crate) fn carries(&mut self, newer: CommandId, folded: &[CommandId]) {
        for id in folded {
            let Some(kept) = self.kept.get_mut(id) else {
                continue;
            };
            if matches!(self.carried.get(id), Some(Carrier::Answered(answer)) if answer.is_ok()) {
                continue;
            }
            self.carried.insert(*id, Carrier::By(newer));
            if let Some(held) = kept.held.take() {
                self.awaiting.insert(*id, held.error);
            }
        }
    }

    /// The newer change carrying command `id`, if one does.
    pub(crate) fn carrier(&self, id: CommandId) -> Option<&Carrier> {
        self.carried.get(&id)
    }

    /// Carried command `id` failed with `error`: its answer waits for its
    /// carrier's.
    pub(crate) fn await_carrier(&mut self, id: CommandId, error: BackendError) {
        self.awaiting.insert(id, error);
    }

    /// Command `id` was answered, whatever the answer: if it was a
    /// queue's, that queue's next may go.
    pub(crate) fn lane_answered(&mut self, id: CommandId) {
        if self.send_lane == Some(id) {
            self.send_lane = None;
        }
        if self.other_lane == Some(id) {
            self.other_lane = None;
        }
    }

    /// The queue's command `id` went: its class's next waits for its
    /// answer.
    pub(crate) fn lane_went(&mut self, id: CommandId) {
        match self.class(id) {
            Some(Class::Sends) => self.send_lane = Some(id),
            Some(Class::Other) => self.other_lane = Some(id),
            None => {}
        }
    }

    /// A command of `class`'s queue is on its way.
    pub(crate) fn lane_moving(&self, class: Class) -> bool {
        match class {
            Class::Sends => self.send_lane.is_some(),
            Class::Other => self.other_lane.is_some(),
        }
    }

    /// Going too fast has a queue in `class`: one on its way, held, or
    /// (your sends) sends waiting in it.
    pub(crate) fn lane_busy(&self, class: Class) -> bool {
        self.lane_moving(class)
            || self.any_limited(class)
            || (class == Class::Sends && self.waiting.iter().any(|w| w.behind_limit))
    }

    /// Commands of `class` refused for going too fast are held.
    pub(crate) fn any_limited(&self, class: Class) -> bool {
        self.kept
            .values()
            .any(|k| class_of(k) == class && k.held.as_ref().is_some_and(|h| h.limited))
    }

    /// The held commands not in the queue that are due by `now`.
    pub(crate) fn due(&self, now: Moment) -> Vec<CommandId> {
        self.kept
            .iter()
            .filter(|(_, k)| k.held.as_ref().is_some_and(|h| !h.limited && h.due <= now))
            .map(|(id, _)| *id)
            .collect()
    }

    /// The oldest command in `class`'s queue, and when its wait ends.
    pub(crate) fn oldest_limited(&self, class: Class) -> Option<(CommandId, Moment)> {
        self.kept
            .iter()
            .filter(|(_, k)| class_of(k) == class)
            .find_map(|(id, k)| k.held.as_ref().filter(|h| h.limited).map(|h| (*id, h.due)))
    }

    /// The soonest wait of a held command not in the queue.
    pub(crate) fn next_due(&self) -> Option<Moment> {
        self.kept
            .values()
            .filter_map(|k| k.held.as_ref().filter(|h| !h.limited).map(|h| h.due))
            .min()
    }

    /// Held command `id` goes again now, as `command` (made afresh, for
    /// a subscription).
    pub(crate) fn went_again(&mut self, id: CommandId, command: Command) {
        if let Some(kept) = self.kept.get_mut(&id) {
            kept.command = command;
            kept.held = None;
        }
    }

    /// Why held command `id` last failed (its answer, given up on).
    pub(crate) fn last_failure(&self, id: CommandId) -> Option<BackendError> {
        self.kept
            .get(&id)
            .and_then(|k| k.held.as_ref())
            .map(|h| h.error.clone())
    }

    /// Your send `id` landed by its own message (O7): settled as if
    /// answered. It never goes again, holds no queue or channel back, and
    /// its answer, if one is on its way, is dropped when it comes
    /// ([`Retrying::answer_of_landed`]).
    pub(crate) fn landed(&mut self, id: CommandId) {
        self.lane_answered(id);
        if let Some(kept) = self.kept.remove(&id)
            && kept.held.is_none()
            && let Some(channel) = kept.channel
        {
            self.landed.insert(id, channel);
        }
    }

    /// Command `id`'s answer is that of a send that landed by its own
    /// message: nobody's but its channel's slow mode (the channel), and no
    /// longer awaited.
    pub(crate) fn answer_of_landed(&mut self, id: CommandId) -> Option<ChannelId> {
        self.landed.remove(&id)
    }

    /// A send of yours to `channel` failed and isn't answered yet (held,
    /// or on its way again): later ones wait behind it.
    pub(crate) fn channel_failed(&self, channel: ChannelId) -> bool {
        self.kept
            .values()
            .any(|k| k.channel == Some(channel) && k.first_failed.is_some())
    }

    /// A new send to `channel` must wait: one before it failed, or waits.
    pub(crate) fn channel_held(&self, channel: ChannelId) -> bool {
        self.channel_failed(channel) || self.waiting.iter().any(|w| w.channel == channel)
    }

    /// Your send `local` waits to go.
    pub(crate) fn wait_send(&mut self, waiting: Waiting) {
        self.waiting.push(waiting);
    }

    /// The channels your waiting sends go to (repeats included).
    pub(crate) fn waiting_channels(&self) -> impl Iterator<Item = ChannelId> + '_ {
        self.waiting.iter().map(|w| w.channel)
    }

    /// How many of your sends wait their turn.
    pub(crate) fn sends_waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Your sends waiting, in the order written (put back what still
    /// waits: [`Retrying::put_back`]).
    pub(crate) fn take_waiting(&mut self) -> Vec<Waiting> {
        std::mem::take(&mut self.waiting)
    }

    /// `waiting` still waits, before any written since.
    pub(crate) fn put_back(&mut self, mut waiting: Vec<Waiting>) {
        waiting.append(&mut self.waiting);
        self.waiting = waiting;
    }

    /// Forgets everything (someone else, or nobody, is signed in: nothing
    /// goes again for them); those held or waiting for their carrier,
    /// with why they last failed.
    pub(crate) fn clear(&mut self) -> Vec<(CommandId, BackendError)> {
        let old = std::mem::take(self);
        let mut all: Vec<_> = old
            .kept
            .into_iter()
            .filter_map(|(id, kept)| kept.held.map(|h| (id, h.error)))
            .chain(old.awaiting)
            .collect();
        all.sort_by_key(|(id, _)| *id);
        all
    }
}

/// The class `kept` is in.
fn class_of(kept: &Kept) -> Class {
    if kept.channel.is_some() {
        Class::Sends
    } else {
        Class::Other
    }
}
