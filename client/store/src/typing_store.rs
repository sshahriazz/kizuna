//! Who is typing (slice 8.2): per conversation, the people typing now,
//! each until their signal expires (`messaging.typing_started` names how
//! long) or they post; and the person's own signal, sent at most once per
//! [`limits::TYPING_THROTTLE_MS`] per conversation.
//!
//! Time is the caller's ([`Moment`]): the engine expires signals at the
//! wake [`TypingNow::next_expiry`] gives it. Signing out or in forgets
//! them.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use kizuna_client_core::backend::messaging::limits;
use kizuna_client_core::backend::{ChannelId, Moment, PersonId, Push};

/// The catalog's `typing_line`: who is typing in a conversation, the
/// person themself left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypingLine {
    /// "Mei Chen is typing…"
    One(PersonId),
    /// "Mateo and Elena are typing…"
    Two(PersonId, PersonId),
    /// "Several people are typing…" (three or more).
    Several,
}

impl TypingLine {
    /// The line in words, each person by `name`.
    #[must_use]
    pub fn words(self, name: impl Fn(PersonId) -> String) -> String {
        match self {
            Self::One(a) => format!("{} is typing…", name(a)),
            Self::Two(a, b) => format!("{} and {} are typing…", name(a), name(b)),
            Self::Several => "Several people are typing…".to_owned(),
        }
    }
}

/// The typing store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypingNow {
    /// Who types where, each until when; in the order they started.
    typing: BTreeMap<ChannelId, Vec<(PersonId, Moment)>>,
    /// When the person's own signal last went, per conversation.
    announced: HashMap<ChannelId, Moment>,
}

impl TypingNow {
    /// Who types in `channel` at `now`, in the order they started.
    #[must_use]
    pub fn typing(&self, channel: ChannelId, now: Moment) -> Vec<PersonId> {
        self.typing.get(&channel).map_or_else(Vec::new, |list| {
            list.iter()
                .filter(|(_, until)| *until > now)
                .map(|(p, _)| *p)
                .collect()
        })
    }

    /// The catalog's `typing_line` for `channel` at `now`, without `me`
    /// (`None`: nobody else types).
    #[must_use]
    pub fn typing_line(
        &self,
        channel: ChannelId,
        me: Option<PersonId>,
        now: Moment,
    ) -> Option<TypingLine> {
        let others: Vec<PersonId> = self
            .typing(channel, now)
            .into_iter()
            .filter(|p| Some(*p) != me)
            .collect();
        match others.as_slice() {
            [] => None,
            [a] => Some(TypingLine::One(*a)),
            [a, b] => Some(TypingLine::Two(*a, *b)),
            _ => Some(TypingLine::Several),
        }
    }

    /// When the next signal expires, if any.
    #[must_use]
    pub fn next_expiry(&self) -> Option<Moment> {
        self.typing
            .values()
            .flat_map(|list| list.iter().map(|(_, until)| *until))
            .min()
    }

    /// The person is typing in `channel` at `now`: true if their signal
    /// may go (not within [`limits::TYPING_THROTTLE_MS`] of the last one
    /// there), and it counts as sent.
    pub fn may_announce(&mut self, channel: ChannelId, now: Moment) -> bool {
        let throttle = Duration::from_millis(u64::from(limits::TYPING_THROTTLE_MS));
        if self
            .announced
            .get(&channel)
            .is_some_and(|last| now < *last + throttle)
        {
            return false;
        }
        self.announced.insert(channel, now);
        true
    }

    /// Something the server pushed, at `now`; the conversation whose
    /// typists changed, if any. A message posted ends its author's signal.
    pub fn pushed(&mut self, push: &Push, now: Moment) -> Option<ChannelId> {
        match push {
            Push::TypingStarted(t) => {
                let list = self.typing.entry(t.channel).or_default();
                let until = now + t.expires_in;
                let new = !list.iter().any(|(p, u)| *p == t.person && *u > now);
                list.retain(|(p, _)| *p != t.person);
                list.push((t.person, until));
                new.then_some(t.channel)
            }
            Push::MessagePosted(m, _) => {
                let list = self.typing.get_mut(&m.channel_id)?;
                let before = list.len();
                list.retain(|(p, _)| *p != m.author_id);
                (list.len() != before).then_some(m.channel_id)
            }
            _ => None,
        }
    }

    /// Forgets the signals expired at `now`; the conversations whose
    /// typists changed.
    pub fn expire(&mut self, now: Moment) -> Vec<ChannelId> {
        let mut changed = Vec::new();
        self.typing.retain(|channel, list| {
            let before = list.len();
            list.retain(|(_, until)| *until > now);
            if list.len() != before {
                changed.push(*channel);
            }
            !list.is_empty()
        });
        changed
    }

    /// Forgets them (signed out, or someone else signed in); the
    /// conversations that had someone typing.
    pub fn clear(&mut self) -> Vec<ChannelId> {
        self.announced.clear();
        std::mem::take(&mut self.typing).into_keys().collect()
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ChatMessage, MessageKind, Person, Typing};

    use super::*;
    use crate::test_id as id;

    fn typed(person: &str) -> Push {
        Push::TypingStarted(Typing {
            channel: id("general"),
            person: id(person),
            expires_in: Duration::from_secs(6),
        })
    }

    #[test]
    fn signals_expire_and_the_line_leaves_the_person_out() {
        let mut t = TypingNow::default();
        let (general, t0) = (id("general"), Moment::ZERO);
        let me = Some(id::<Person>("ada"));
        assert_eq!(t.pushed(&typed("mei"), t0), Some(general));
        assert_eq!(t.pushed(&typed("mei"), t0), None, "the same signal again");
        t.pushed(&typed("ada"), t0);
        assert_eq!(
            t.typing_line(general, me, t0),
            Some(TypingLine::One(id("mei")))
        );
        t.pushed(&typed("lin"), t0);
        t.pushed(&typed("raj"), t0);
        assert_eq!(t.typing_line(general, me, t0), Some(TypingLine::Several));
        let line = TypingLine::Two(id("mei"), id("lin")).words(|_| "X".into());
        assert_eq!(line, "X and X are typing…");
        let later = t0 + Duration::from_secs(6);
        assert_eq!(t.next_expiry(), Some(later));
        assert_eq!(t.expire(later), [general]);
        assert_eq!(t.typing_line(general, me, later), None);
    }

    #[test]
    fn posting_ends_a_signal_and_signing_out_forgets_them() {
        let mut t = TypingNow::default();
        let (general, t0) = (id("general"), Moment::ZERO);
        t.pushed(&typed("mei"), t0);
        t.pushed(&typed("lin"), t0);
        let text = MessageKind::Text("hi".into());
        let posted = ChatMessage::new(general, id("m1"), 1, id("mei"), text, 1);
        let posted = Push::MessagePosted(Box::new(posted), None);
        assert_eq!(t.pushed(&posted, t0), Some(general));
        assert_eq!(t.typing(general, t0), [id::<Person>("lin")]);
        assert_eq!(t.clear(), [general]);
        assert!(t.typing(general, t0).is_empty());
    }

    #[test]
    fn the_person_s_own_signal_goes_at_most_every_few_seconds() {
        let mut t = TypingNow::default();
        let (general, t0) = (id("general"), Moment::ZERO);
        assert!(t.may_announce(general, t0));
        assert!(!t.may_announce(general, t0 + Duration::from_secs(1)));
        let throttle = Duration::from_millis(u64::from(limits::TYPING_THROTTLE_MS));
        assert!(t.may_announce(general, t0 + throttle));
    }
}
