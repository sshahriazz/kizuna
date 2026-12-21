//! The rail's Direct messages tile (docs/04 §9.5): "a count badge for
//! unread DMs".
//!
//! - **Topics:** [`Topic::Dms`] (each DM's newest message),
//!   [`Topic::ReadStates`] (where each is read up to) and
//!   [`Topic::NotificationPrefs`] (a muted DM isn't counted). Nothing else
//!   is read: a presence or a name changing never redraws the rail.
//! - **Args:** the minute the mutes are read at; the rail moves it on when
//!   a timed mute stops counting (its own model says when).

use kizuna_client_engine::{Engine, Topic};

use crate::ViewModel;
use crate::channel::Minute;

/// How many DMs not muted have messages not read yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DmBadgeModel {
    /// The badge's count (the kit hears it with the tile's name).
    pub unread: u32,
}

impl ViewModel for DmBadgeModel {
    type Args = Minute;

    fn topics(_engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        vec![Topic::Dms, Topic::NotificationPrefs, Topic::ReadStates]
    }

    fn build(engine: &Engine, now: &Self::Args) -> Self {
        let reads = engine.read_states();
        let prefs = engine.notifications();
        let now_ms = now.unix_ms();
        let unread = engine
            .dms()
            .list()
            .iter()
            .filter(|dm| reads.read_seq(dm.channel).is_some_and(|r| dm.last_seq > r))
            .filter(|dm| !prefs.channel_muted(dm.channel, None, now_ms))
            .count();
        Self {
            unread: u32::try_from(unread).unwrap_or(u32::MAX),
        }
    }
}
