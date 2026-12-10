//! DMs and group DMs (slices 9.1, 9.2): a DM is a channel with no
//! workspace, one per pair of people; a group DM one of up to
//! [`limits::GROUP_DM_PEOPLE_MAX`] people. Their messages go through
//! messaging like any channel's.

use super::limits;
use crate::backend::{ChannelId, MessageId, PersonId};

/// The newest message of a DM, for its row's preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastMessage {
    pub id: MessageId,
    pub author: PersonId,
    /// Its text; empty when it can't be read.
    pub text: String,
    /// Unix ms.
    pub created_at_ms: i64,
    /// Its key is gone, or couldn't be had: shown as such.
    pub unreadable: bool,
}

/// A DM or group DM the person is in (the catalog's `ChannelMember`, as
/// its participants).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dm {
    /// The DM's channel: send, read and subscribe with it.
    pub channel: ChannelId,
    /// Everyone in it but the person.
    pub participants: Vec<PersonId>,
    /// `None` when the server didn't say.
    pub created_by: Option<PersonId>,
    pub created_at_ms: i64,
    /// Its head's `last_message_seq` (0: no message yet).
    pub last_seq: u64,
    /// `None`: no message yet.
    pub last_message: Option<LastMessage>,
    /// What the list is ordered by: the last message's time, else when it
    /// was made.
    pub activity_ms: i64,
    /// A group DM (even with one person left in it).
    pub group: bool,
    /// A group's name; empty: none (named after the others).
    pub name: String,
}

impl Dm {
    /// The DM with exactly `people` (besides the person): the same
    /// participants, in any order, and a group only when more than one.
    #[must_use]
    pub fn is_with(&self, people: &[PersonId]) -> bool {
        let mut mine = self.participants.clone();
        let mut asked = people.to_vec();
        mine.sort();
        asked.sort();
        asked.dedup();
        mine == asked && self.group == (asked.len() > 1)
    }
}

/// Which DMs `conversation.fetch_dms` asks for: a page, newest activity
/// first, found by name when `query` isn't empty.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DmQuery {
    /// Empty: all; at most [`limits::DM_QUERY_MAX`] characters.
    pub query: String,
    /// At most [`limits::DMS_PAGE_MAX`]; 0: the server's page.
    pub limit: u32,
    /// The next page: the previous page's last DM and its activity.
    pub after: Option<(ChannelId, i64)>,
}

impl DmQuery {
    /// Checked by the contract's rules.
    ///
    /// # Errors
    /// [`limits::DM_QUERY_TOO_LONG`].
    pub fn check(&self) -> Result<(), &'static str> {
        if self.query.trim().chars().count() > limits::DM_QUERY_MAX {
            return Err(limits::DM_QUERY_TOO_LONG);
        }
        Ok(())
    }

    /// The whole list, not a search.
    #[must_use]
    pub fn is_list(&self) -> bool {
        self.query.trim().is_empty()
    }
}

/// A page of DMs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DmPage {
    pub dms: Vec<Dm>,
    /// More after the last one.
    pub more: bool,
}

/// The people a DM is opened with, or added to a group: someone, not
/// twice, and no more than a group holds with the person.
///
/// # Errors
/// [`limits::ONE_PERSON`] (nobody, or only `me`), or
/// [`limits::TOO_MANY_PEOPLE`].
pub fn group_people(people: &[PersonId], me: Option<PersonId>) -> Result<(), &'static str> {
    let mut others: Vec<PersonId> = people.iter().copied().filter(|p| Some(*p) != me).collect();
    others.sort();
    others.dedup();
    if others.is_empty() {
        return Err(limits::ONE_PERSON);
    }
    if others.len() + 1 > limits::GROUP_DM_PEOPLE_MAX {
        return Err(limits::TOO_MANY_PEOPLE);
    }
    Ok(())
}
