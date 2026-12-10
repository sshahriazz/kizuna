//! DMs and group DMs (slices 9.1, 9.2), as the server answers them (C21):
//! the mock person may message anyone who shares a workspace with them;
//! opening a DM again gives the same one. Messages in DMs are
//! messaging's (`sending`, C22).

use std::collections::HashMap;

use kizuna_contract_conversation::{self as conversation, group_dms};

use super::MockBackend;
use super::directory::{forbidden, invalid};
use super::messaging::new_id;
use super::threads::Forum;
use crate::backend::{
    ApiError, ChannelId, ConversationReply, Dm, DmPage, DmQuery, ErrorCode, PersonId, Thread,
};
use crate::mock::{ME_ID, person_with_id};

/// What the mock keeps of conversation beyond workspaces' channels (C21):
/// the mock person's DMs, the threads made, and each forum's tags and
/// posts.
#[derive(Debug, Clone, Default)]
pub(super) struct Talk {
    /// The mock person's DMs and groups (`participants`: the others).
    pub(super) dms: Vec<Dm>,
    /// Every thread made.
    pub(super) threads: Vec<Thread>,
    /// Each forum's tags and posts, by its channel.
    pub(super) forums: HashMap<ChannelId, Forum>,
}

/// The server's `NOT_FOUND` for a group that isn't the caller's (one
/// answer).
fn no_dm() -> ApiError {
    ApiError::new(ErrorCode::NotFound, group_dms::NO_SUCH_DM)
}

impl MockBackend {
    /// `people` without the mock person, each once, in order, at most a
    /// group's worth; each must share a workspace with them. Checked in
    /// the server's order (C32): how many asked, then `nobody` left, then
    /// how many are left, then who they are.
    fn people_to_message(
        &self,
        people: &[PersonId],
        nobody: &str,
    ) -> Result<Vec<PersonId>, ApiError> {
        if people.len() > group_dms::GROUP_DM_PEOPLE_MAX {
            return Err(invalid(group_dms::TOO_MANY_PEOPLE));
        }
        let mut others: Vec<PersonId> = Vec::new();
        for p in people {
            if *p != ME_ID && !others.contains(p) {
                others.push(*p);
            }
        }
        if others.is_empty() {
            return Err(invalid(nobody));
        }
        if others.len() >= group_dms::GROUP_DM_PEOPLE_MAX {
            return Err(invalid(group_dms::TOO_MANY_PEOPLE));
        }
        if others.iter().any(|p| !self.shares_a_workspace(*p)) {
            return Err(forbidden(conversation::CANT_DM));
        }
        Ok(others)
    }

    /// `conversation.open_dm`: the DM (or group) with exactly these
    /// people, made if there is none.
    pub(super) fn open_dm(&mut self, people: &[PersonId]) -> Result<ConversationReply, ApiError> {
        let others = self.people_to_message(people, conversation::ONE_PERSON)?;
        if let Some(dm) = self.talk.dms.iter().find(|d| d.is_with(&others)) {
            return Ok(ConversationReply::Dm(dm.clone()));
        }
        let dm = Dm {
            channel: new_id(&mut self.rng),
            group: others.len() > 1,
            participants: others,
            created_by: Some(ME_ID),
            created_at_ms: self.now_ms,
            last_seq: 0,
            last_message: None,
            activity_ms: self.now_ms,
            name: String::new(),
        };
        self.talk.dms.push(dm.clone());
        // A new channel: no starting history.
        self.log.entry(dm.channel).or_default();
        Ok(ConversationReply::Dm(dm))
    }

    /// `conversation.fetch_dms`: newest activity first, a page at a time,
    /// found by a participant's name or username, or a group's name.
    pub(super) fn fetch_dms(&self, query: &DmQuery) -> Result<ConversationReply, ApiError> {
        query.check().map_err(invalid)?;
        let q = query.query.trim().to_lowercase();
        let matches = |dm: &Dm| {
            q.is_empty()
                || dm.name.to_lowercase().contains(&q)
                || dm.participants.iter().any(|p| {
                    person_with_id(*p).is_some_and(|m| {
                        m.username.starts_with(&q)
                            || m.name
                                .to_lowercase()
                                .split_whitespace()
                                .any(|w| w.starts_with(&q))
                    })
                })
        };
        let mut dms: Vec<&Dm> = self.talk.dms.iter().filter(|d| matches(d)).collect();
        dms.sort_by_key(|d| std::cmp::Reverse((d.activity_ms, d.channel)));
        if let Some((channel, activity)) = query.after {
            dms.retain(|d| (d.activity_ms, d.channel) < (activity, channel));
        }
        let limit = match query.limit {
            0 => conversation::DMS_PAGE_DEFAULT,
            n => n.min(conversation::DMS_PAGE_MAX),
        };
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        Ok(ConversationReply::Dms(DmPage {
            more: dms.len() > limit,
            dms: dms.into_iter().take(limit).cloned().collect(),
        }))
    }

    /// The mock person's group `channel`, or the server's refusal.
    fn group(&mut self, channel: ChannelId) -> Result<&mut Dm, ApiError> {
        let dm = self
            .talk
            .dms
            .iter_mut()
            .find(|d| d.channel == channel)
            .ok_or_else(no_dm)?;
        if !dm.group {
            return Err(invalid(group_dms::NOT_A_GROUP));
        }
        Ok(dm)
    }

    /// `conversation.add_to_group_dm`: those in it already are skipped.
    /// The people are checked before the group, as the server does.
    pub(super) fn add_to_group_dm(
        &mut self,
        channel: ChannelId,
        people: &[PersonId],
    ) -> Result<ConversationReply, ApiError> {
        let others = self.people_to_message(people, group_dms::NOBODY_TO_ADD)?;
        let dm = self.group(channel)?;
        let mut now = dm.participants.clone();
        for p in others {
            if !now.contains(&p) {
                now.push(p);
            }
        }
        if now.len() + 1 > group_dms::GROUP_DM_PEOPLE_MAX {
            return Err(invalid(group_dms::TOO_MANY_PEOPLE));
        }
        dm.participants = now;
        Ok(ConversationReply::Dm(dm.clone()))
    }

    /// `conversation.rename_group_dm`: empty removes the name.
    pub(super) fn rename_group_dm(
        &mut self,
        channel: ChannelId,
        name: &str,
    ) -> Result<ConversationReply, ApiError> {
        let dm = self.group(channel)?;
        dm.name = group_dms::group_name(name).map_err(invalid)?;
        Ok(ConversationReply::Dm(dm.clone()))
    }

    /// `conversation.leave_group_dm`: gone from the mock person's list.
    /// One they aren't in (any more): the same answer, as the server's
    /// (C32).
    pub(super) fn leave_group_dm(
        &mut self,
        channel: ChannelId,
    ) -> Result<ConversationReply, ApiError> {
        if self
            .talk
            .dms
            .iter()
            .any(|d| d.channel == channel && !d.group)
        {
            return Err(invalid(group_dms::NOT_A_GROUP));
        }
        self.talk.dms.retain(|d| d.channel != channel);
        Ok(ConversationReply::LeftDm { channel })
    }
}
