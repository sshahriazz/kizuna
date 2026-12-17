//! The open DM's header (docs/04 §9.5 "Pane header (and the channel
//! header)"): the person with their presence, or the group's faces, name
//! and size.
//!
//! - **Topics:** [`Topic::Dms`] (the DM as the list has it),
//!   [`Topic::People`] (names) and [`Topic::Presence`] (the person's
//!   dot). Nothing else is read.

use kizuna_client_core::backend::{ChannelId, PersonId};
use kizuna_client_engine::{Engine, Topic};

use super::{DmFace, DmPresence, face, people_count, title};
use crate::ViewModel;

/// The faces a group's header shows; the rest are counted (the kit's
/// avatar stack).
pub const HEADER_FACES: usize = 3;

/// Which DM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DmHeaderArgs {
    pub channel: ChannelId,
}

/// The DM the header names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HeaderDm {
    pub channel: ChannelId,
    /// The person, or the group's title ([`super::title`]).
    pub title: String,
    pub group: bool,
    /// A group's own name (empty: none), as Rename starts from.
    pub name: String,
    /// Everyone in it but you, in the server's order.
    pub people: Vec<PersonId>,
    /// The person, or a group's first [`HEADER_FACES`].
    pub faces: Vec<DmFace>,
    /// The person's, in a 1:1 DM.
    pub presence: Option<DmPresence>,
    /// Under the title: the person's presence ("Away"), or how many are
    /// in the group, you too ("4 people").
    pub subtitle: String,
    /// "Mei Chen, away", or "Plans, 4 people": the heading as heard.
    pub a11y_label: String,
}

/// The DM header: the DM, once the list has it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DmHeaderModel {
    pub dm: Option<HeaderDm>,
}

impl ViewModel for DmHeaderModel {
    type Args = DmHeaderArgs;

    fn topics(_engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        vec![Topic::Dms, Topic::People, Topic::Presence]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let dm = engine.dms().get(args.channel).map(|dm| {
            let title = title(engine, dm);
            let presence = (!dm.group)
                .then(|| dm.participants.first())
                .flatten()
                .map(|p| DmPresence::of(engine, *p));
            let subtitle = match presence {
                Some(p) => p.word().to_owned(),
                None => people_count(dm.participants.len().saturating_add(1)),
            };
            let a11y_label = match presence {
                Some(p) => format!("{title}, {}", p.spoken()),
                None => format!("{title}, {subtitle}"),
            };
            HeaderDm {
                channel: dm.channel,
                title,
                group: dm.group,
                name: dm.name.clone(),
                people: dm.participants.clone(),
                faces: dm
                    .participants
                    .iter()
                    .take(if dm.group { HEADER_FACES } else { 1 })
                    .map(|p| face(engine, *p))
                    .collect(),
                presence,
                subtitle,
                a11y_label,
            }
        });
        Self { dm }
    }
}
