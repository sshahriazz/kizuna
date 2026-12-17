//! The rail's Direct messages tile (docs/04 §9.5): "a count badge for
//! unread DMs".
//!
//! - **Topics:** [`Topic::Dms`] (each DM's newest message) and
//!   [`Topic::ReadStates`] (where each is read up to). Nothing else is
//!   read: a presence or a name changing never redraws the rail.
//!
//! Not yet: muted DMs left out of the count (F-S8).

use kizuna_client_engine::{Engine, Topic};

use crate::ViewModel;

/// How many DMs have messages not read yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DmBadgeModel {
    /// The badge's count (the kit hears it with the tile's name).
    pub unread: u32,
}

impl ViewModel for DmBadgeModel {
    type Args = ();

    fn topics(_engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        vec![Topic::Dms, Topic::ReadStates]
    }

    fn build(engine: &Engine, _args: &Self::Args) -> Self {
        let reads = engine.read_states();
        let unread = engine
            .dms()
            .list()
            .iter()
            .filter(|dm| reads.read_seq(dm.channel).is_some_and(|r| dm.last_seq > r))
            .count();
        Self {
            unread: u32::try_from(unread).unwrap_or(u32::MAX),
        }
    }
}
