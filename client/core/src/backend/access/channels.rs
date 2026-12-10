//! A channel's access list (slice 5.2; the editor 10.2) and mutes: who
//! sees, posts in and manages it, and who may not post there for now.

use kizuna_contract_access::{self as contract, channel_access as wire};

use super::Subject;
use crate::backend::{ChannelId, PersonId, WorkspaceId};

/// What someone on a channel's list may do there (its access rule, as the
/// editor shows it): each level includes the ones below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccessLevel {
    /// See it and read it.
    See,
    /// Post in it too.
    Post,
    /// Change its settings and access too.
    Manage,
}

impl AccessLevel {
    /// The contract's level.
    #[must_use]
    pub fn to_wire(self) -> contract::AccessLevel {
        match self {
            Self::See => contract::AccessLevel::See,
            Self::Post => contract::AccessLevel::Post,
            Self::Manage => contract::AccessLevel::Manage,
        }
    }

    /// The app's level (`None`: unspecified, "taken off").
    #[must_use]
    pub fn from_wire(level: contract::AccessLevel) -> Option<Self> {
        match level {
            contract::AccessLevel::See => Some(Self::See),
            contract::AccessLevel::Post => Some(Self::Post),
            contract::AccessLevel::Manage => Some(Self::Manage),
            contract::AccessLevel::Unspecified => None,
        }
    }
}

/// One line of a channel's access list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelAccessEntry {
    pub who: Subject,
    pub level: AccessLevel,
    /// Unix ms; `None`: for good.
    pub until_ms: Option<i64>,
}

/// A channel's access list and its mutes in force
/// (`access.fetch_channel_access`):
/// the catalog's `ChannelAccess`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelAccess {
    pub workspace: WorkspaceId,
    pub channel: ChannelId,
    pub is_private: bool,
    /// Roles most senior first, then people.
    pub entries: Vec<ChannelAccessEntry>,
    /// Ending soonest first.
    pub mutes: Vec<ChannelMute>,
}

impl ChannelAccess {
    /// `who`'s line, if they are on the list by name.
    #[must_use]
    pub fn entry(&self, who: Subject) -> Option<&ChannelAccessEntry> {
        self.entries.iter().find(|e| e.who == who)
    }

    /// The list as `change` leaves it (its mutes stay); false if it isn't
    /// this channel's or changes nothing.
    pub fn apply(&mut self, change: &ChannelAccessChange) -> bool {
        if change.channel != self.channel {
            return false;
        }
        let before = self.clone();
        self.is_private = change.is_private;
        match change.level {
            None => self.entries.retain(|e| e.who != change.who),
            Some(level) => {
                let entry = ChannelAccessEntry {
                    who: change.who,
                    level,
                    until_ms: change.until_ms,
                };
                match self.entries.iter_mut().find(|e| e.who == change.who) {
                    Some(have) => *have = entry,
                    // A role before the people; a person last.
                    None => match change.who {
                        Subject::Role(_) => {
                            let at = self
                                .entries
                                .iter()
                                .position(|e| matches!(e.who, Subject::Person(_)))
                                .unwrap_or(self.entries.len());
                            self.entries.insert(at, entry);
                        }
                        Subject::Person(_) => self.entries.push(entry),
                    },
                }
            }
        }
        *self != before
    }

    /// The mutes as `mute` leaves them; false if it isn't this channel's
    /// or changes nothing.
    pub fn apply_mute(&mut self, mute: &ChannelMute) -> bool {
        if mute.channel != self.channel {
            return false;
        }
        let before = self.mutes.clone();
        self.mutes.retain(|m| m.person != mute.person);
        if mute.until_ms.is_some() {
            self.mutes.push(mute.clone());
            self.mutes.sort_by_key(|m| (m.until_ms, m.person));
        }
        self.mutes != before
    }
}

/// A channel's access for one person or role, as it is now
/// (`access.set_channel_access` and `remove_channel_access`, and their
/// events).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelAccessChange {
    pub workspace: WorkspaceId,
    pub channel: ChannelId,
    pub who: Subject,
    /// `None`: taken off the list (a person may still see it through a
    /// role).
    pub level: Option<AccessLevel>,
    /// How many people it has by its list now.
    pub member_count: u32,
    pub until_ms: Option<i64>,
    pub is_private: bool,
}

/// How long a mute lasts (the contract's `MuteFor`, the choices offered).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MuteFor {
    Hour,
    Day,
    Week,
}

impl MuteFor {
    /// The contract's.
    #[must_use]
    pub fn to_wire(self) -> wire::MuteFor {
        match self {
            Self::Hour => wire::MuteFor::Hour,
            Self::Day => wire::MuteFor::Day,
            Self::Week => wire::MuteFor::Week,
        }
    }

    /// How long, in ms.
    #[must_use]
    pub fn ms(self) -> i64 {
        wire::mute_ms(self.to_wire()).unwrap_or(0)
    }
}

/// Someone muted in a channel, or no longer (the catalog's `ChannelMute`):
/// they see and read it, but don't post or react there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelMute {
    pub workspace: WorkspaceId,
    pub channel: ChannelId,
    pub person: PersonId,
    /// Unix ms; `None`: not muted (unmuted).
    pub until_ms: Option<i64>,
    pub reason: String,
    /// Who muted (or unmuted) them.
    pub set_by: Option<PersonId>,
}
