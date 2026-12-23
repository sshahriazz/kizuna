//! A DM's or group's details (docs/04 §9.5 "Right panel"; the sample's details, which name the
//! conversation and lead to what is in it): the person as they are now, or the group's name and
//! who is in it.
//!
//! - **Topics:** [`Topic::Dms`] (the DM), [`Topic::People`] (names, usernames, statuses),
//!   [`Topic::Presence`] and [`Topic::Connection`] (their presence) and [`Topic::Head`] of it
//!   (its pin count). A group holds few people, so all of them are built.

use kizuna_client_core::backend::{ChannelId, PersonId};
use kizuna_client_engine::{Engine, Topic};

use super::words::pins_label;
use crate::ViewModel;
use crate::dms::{DmPresence, people_count, title};
use crate::people::words::status_line;

/// Which DM, and the minute their statuses are read at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmDetailsArgs {
    pub channel: ChannelId,
    pub now_ms: i64,
}

/// Someone in it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DmPerson {
    pub id: PersonId,
    pub name: String,
    /// "@mei.chen" (empty: not known yet).
    pub username: String,
    pub presence: DmPresence,
    /// "Heads down" with its emoji (empty: none showing).
    pub status: String,
    /// "Mei Chen, away, 🎧 Heads down".
    pub a11y_label: String,
}

/// The DM's details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmDetailsModel {
    pub channel: ChannelId,
    pub group: bool,
    /// The person's name, or the group's.
    pub title: String,
    /// A group's "4 people", you too.
    pub count: String,
    /// Everyone in it but you: the person alone, in a DM.
    pub people: Vec<DmPerson>,
    /// "Pinned messages, 4".
    pub pins_label: String,
    /// The list has it; else it is on its way (or you left it).
    pub known: bool,
}

impl ViewModel for DmDetailsModel {
    type Args = DmDetailsArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Connection,
            Topic::Dms,
            Topic::Head(args.channel),
            Topic::People,
            Topic::Presence,
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let pins_label = pins_label(engine.messages().pin_count(args.channel));
        let Some(dm) = engine.dms().get(args.channel) else {
            return Self {
                channel: args.channel,
                group: false,
                title: String::new(),
                count: String::new(),
                people: Vec::new(),
                pins_label,
                known: false,
            };
        };
        Self {
            channel: args.channel,
            group: dm.group,
            title: title(engine, dm),
            count: people_count(dm.participants.len().saturating_add(1)),
            people: dm
                .participants
                .iter()
                .map(|p| person(engine, *p, args.now_ms))
                .collect(),
            pins_label,
            known: true,
        }
    }
}

/// `id` as the details show them.
fn person(engine: &Engine, id: PersonId, now_ms: i64) -> DmPerson {
    let people = engine.people();
    let name = people.name(id);
    let profile = people.get(id);
    let presence = DmPresence::of(engine, id);
    let status = profile
        .and_then(|p| p.status.as_ref())
        .filter(|s| s.shows_at(now_ms))
        .map(|s| status_line(&s.emoji, &s.text))
        .unwrap_or_default();
    let mut a11y_label = format!("{name}, {}", presence.spoken());
    if !status.is_empty() {
        a11y_label.push_str(", ");
        a11y_label.push_str(&status);
    }
    DmPerson {
        id,
        username: profile
            .filter(|p| !p.username.is_empty())
            .map(|p| format!("@{}", p.username))
            .unwrap_or_default(),
        name,
        presence,
        status,
        a11y_label,
    }
}
