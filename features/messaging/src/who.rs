//! Who reacted (docs/04 §8.8.5 "Who reacted: the tooltip"): the first time a reaction chip's
//! tooltip is wanted (the pointer comes onto it, or focus does), the screen asks the server
//! for that emoji's first page of reactors; until it answers, and whenever the count has moved
//! since, the chip says how many ("12 people reacted with :party-popper:"). The answer is kept
//! per message and emoji with the count it was for, and its sentences made once: the tooltip's
//! (the emoji by shortcode) and the description's (by name). People the cache can't name are
//! fetched, and the sentences made again as they come (each refresh).
//!
//! A fetch that failed isn't sent again for that message, emoji and count (the chip keeps
//! saying how many); a new count asks again, and so does every chip once the connection is back
//! after dropping (what failed may have failed for want of it).
//!
//! The rows read the sentences as they draw ([`Tips`], shared with [`crate::rows::Acts`]); a row
//! whose sentences changed is drawn again.

use std::collections::{HashMap, HashSet};

use gpui::{Context, SharedString};
use kizuna_client_view::channel::actions::{reactors_intent, unknown_people};
use kizuna_client_view::channel::reactors::sentence;
use kizuna_client_view::channel::{ChannelRow, RowKey};
use kizuna_session::{CommandId, MessageId, MessagingReply, Outcome, PersonId, Reply};
use kizuna_ui_kit::emoji::catalog;

use crate::screen::ChannelScreen;

/// One emoji's reactors on one message, as last fetched.
struct Known {
    /// The count they were fetched at.
    count: u32,
    people: Vec<PersonId>,
    /// "Aiko and you reacted with :party-popper:".
    tooltip: SharedString,
    /// "Aiko and you reacted with party popper".
    description: SharedString,
}

/// The reactors known, and what the rows ask of the screen as they draw.
#[derive(Default)]
pub struct Tips {
    known: HashMap<(MessageId, SharedString), Known>,
    /// Fetches that failed: the message, emoji and count they were for.
    failed: HashSet<(MessageId, SharedString, u32)>,
    /// The row whose reactions bar takes focus as it next draws (→ on the keyboard's message);
    /// gone after the list's next frame either way.
    pub entering: Option<RowKey>,
    /// The row whose menu is open: it keeps its toolbar meanwhile.
    pub menu: Option<RowKey>,
    /// The connection is down (since it was last seen up).
    down: bool,
}

impl Tips {
    /// Nothing known yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.known.is_empty() && self.failed.is_empty()
    }

    /// The connection is `up` now, or not: back up after dropping, the fetches that failed may
    /// be asked again.
    pub fn connection(&mut self, up: bool) {
        if up && self.down {
            self.failed.clear();
        }
        self.down = !up;
    }

    /// The tooltip and description last made for `emoji` on `message`, whatever the count
    /// (tests).
    #[must_use]
    pub fn said(&self, message: MessageId, emoji: &str) -> Option<(SharedString, SharedString)> {
        self.known
            .get(&(message, SharedString::from(emoji.to_owned())))
            .map(|k| (k.tooltip.clone(), k.description.clone()))
    }

    /// The tooltip and description for `count` people reacting with `emoji` to `message`, if
    /// they were fetched at that count.
    #[must_use]
    pub fn get(
        &self,
        message: MessageId,
        emoji: &SharedString,
        count: u32,
    ) -> Option<(SharedString, SharedString)> {
        self.known
            .get(&(message, emoji.clone()))
            .filter(|k| k.count == count)
            .map(|k| (k.tooltip.clone(), k.description.clone()))
    }
}

/// What a reaction's name is in each sentence: its first shortcode and its CLDR name (an emoji
/// the build doesn't know: its characters, quoted, then bare).
fn names(emoji: &str) -> (String, String) {
    catalog().lookup(emoji).map_or_else(
        || (format!("\u{201c}{emoji}\u{201d}"), emoji.to_owned()),
        |e| {
            let code = e
                .shortcodes
                .first()
                .map_or_else(|| e.name.to_string(), ToString::to_string);
            (code, e.name.to_string())
        },
    )
}

impl ChannelScreen {
    /// A chip's tooltip is wanted: who reacted with `emoji` to `message` (`count` now), asked
    /// for unless known at that count or already asked.
    pub(crate) fn who_reacted(
        &mut self,
        message: MessageId,
        emoji: SharedString,
        count: u32,
        cx: &mut Context<Self>,
    ) {
        let tips = self.tips.borrow();
        if tips.get(message, &emoji, count).is_some()
            || tips.failed.contains(&(message, emoji.clone(), count))
            || self
                .asked_reactors
                .values()
                .any(|(m, e, c)| *m == message && *e == emoji && *c == count)
        {
            return;
        }
        drop(tips);
        let channel = self.channel_of(message);
        let intent = reactors_intent(channel, message, &emoji);
        let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
        if let Outcome::Sent(id) = outcome {
            self.asked_reactors.insert(id, (message, emoji, count));
        }
    }

    /// The reactors asked for by command `id` came (or not).
    pub(crate) fn reactors_came(
        &mut self,
        id: CommandId,
        reply: Option<&Reply>,
        cx: &mut Context<Self>,
    ) {
        let Some((message, emoji, count)) = self.asked_reactors.remove(&id) else {
            return;
        };
        let Some(Reply::Messaging(MessagingReply::Reactors(page))) = reply else {
            // Not asked again at this count.
            self.tips
                .borrow_mut()
                .failed
                .insert((message, emoji, count));
            return;
        };
        let people = page.people.clone();
        if let Some(fetch) = unknown_people(self.session.read(cx).engine(), &people) {
            self.intent(fetch, cx);
        }
        self.tips.borrow_mut().known.insert(
            (message, emoji),
            Known {
                count,
                people,
                tooltip: SharedString::default(),
                description: SharedString::default(),
            },
        );
        self.retip(cx);
    }

    /// Makes the known sentences again (the people cache moved: names came), drawing again the
    /// rows whose sentences changed.
    pub(crate) fn retip(&mut self, cx: &mut Context<Self>) {
        let mut changed: Vec<MessageId> = Vec::new();
        {
            let engine = self.session.read(cx).engine();
            let (people, me) = (engine.people(), engine.me());
            let mut tips = self.tips.borrow_mut();
            for ((message, emoji), known) in &mut tips.known {
                let (code, name) = names(emoji);
                let tooltip = sentence(people, me, &known.people, known.count, &code);
                if *known.tooltip != *tooltip {
                    known.tooltip = tooltip.into();
                    known.description =
                        sentence(people, me, &known.people, known.count, &name).into();
                    changed.push(*message);
                }
            }
        }
        for message in changed {
            let key = self.key_of(message);
            self.views.borrow().refresh(key, cx);
        }
    }

    /// Forgets the reactors of messages no longer loaded.
    pub(crate) fn forget_tips(&self) {
        let view = self.view.borrow();
        let loaded: std::collections::HashSet<MessageId> = view
            .model()
            .rows
            .as_slice()
            .iter()
            .filter_map(|row| match row {
                ChannelRow::Message(m) => m.id,
                _ => None,
            })
            .collect();
        let mut tips = self.tips.borrow_mut();
        tips.known
            .retain(|(message, _), _| loaded.contains(message));
        tips.failed
            .retain(|(message, _, _)| loaded.contains(message));
    }
}
