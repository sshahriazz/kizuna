//! Conversation beyond a workspace's list (C21): a channel's settings
//! (slice 5.3), joining, leaving and hiding (5.2), its details (5.4), the
//! channels two people share (3.4) and the switcher's search (12.1) here;
//! DMs and group DMs (9.1, 9.2: `dms`), threads (9.3, 9.4: `threads`) and
//! forums (9.5: `forums`) in their own files. The contract owns each rule
//! and each word; these are the shapes the app keeps.

mod dms;
mod forums;
mod threads;

use kizuna_contract_conversation as wire;

pub use self::dms::{Dm, DmPage, DmQuery, LastMessage, group_people};
pub use self::forums::{
    ForumCursor, ForumPage, ForumPost, ForumPostChange, ForumPostUpdated, ForumQuery, ForumSort,
    ForumTag, ForumTagId, ForumTags, TagDraft, check_tags,
};
pub use self::threads::{FollowedThread, FollowedThreads, Thread, ThreadFollowing, ThreadsQuery};
use super::{CategoryId, Channel, ChannelId, PersonId, WorkspaceId};

/// Limits and the server's words for conversation's commands, for forms to
/// check before sending and to show what the server would.
pub mod limits {
    pub use kizuna_contract_conversation::details::DETAILS_MEMBERS_MAX;
    pub use kizuna_contract_conversation::forums::{
        CANT_CHANGE_POST, FORUM_PAGE_DEFAULT, FORUM_PAGE_MAX, FORUM_TAG_EMOJI_MAX,
        FORUM_TAG_NAME_MAX, FORUM_TAGS_MAX, NO_MANAGE_FORUM, NO_SUCH_FORUM, NO_SUCH_POST,
        NO_SUCH_TAG, NO_TAG_NAME, NO_TITLE, POST_TAGS_MAX, POST_TITLE_MAX, TAG_EMOJI_TOO_LONG,
        TAG_NAME_TOO_LONG, TAG_TAKEN, TITLE_TOO_LONG, TOO_MANY_POST_TAGS, TOO_MANY_TAGS,
        VOTE_EMOJI, post_title, tag,
    };
    pub use kizuna_contract_conversation::group_dms::{
        GROUP_DM_PEOPLE_MAX, GROUP_NAME_MAX, GROUP_NAME_TOO_LONG, NO_SUCH_DM, NOBODY_TO_ADD,
        NOT_A_GROUP, TOO_MANY_PEOPLE, group_name,
    };
    pub use kizuna_contract_conversation::joining::{
        ASK_TO_BE_ADDED, BROWSE_MAX, BROWSE_QUERY_MAX, BROWSE_QUERY_TOO_LONG, DEFAULT_STAYS,
        EVERY_CHANNEL_LISTED, LEAVE_INSTEAD, NO_SUCH_CHANNEL,
    };
    pub use kizuna_contract_conversation::search::{
        SEARCH_LIMIT_DEFAULT, SEARCH_LIMIT_MAX, SEARCH_QUERY_MAX, SEARCH_TOO_LONG,
    };
    pub use kizuna_contract_conversation::settings::{
        BAD_SLOWMODE, DEFAULT_CANT_ARCHIVE, NO_ARRANGE, NO_MANAGE, NO_SLOWMODE, SLOWMODE_CHOICES,
    };
    pub use kizuna_contract_conversation::threads::{
        CANT_REPLY, FETCH_THREADS_MAX, FOLLOWED_PAGE_DEFAULT, FOLLOWED_PAGE_MAX, NO_SUCH_ROOT,
        NO_SUCH_THREAD, NOT_THREADABLE,
    };
    pub use kizuna_contract_conversation::{
        BAD_PRIVATE_MEMBERS, CANT_DM, DM_QUERY_MAX, DM_QUERY_TOO_LONG, DMS_PAGE_DEFAULT,
        DMS_PAGE_MAX, ONE_PERSON, PRIVATE_MEMBERS_MAX,
    };
}

/// Where to move a channel in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelPlace {
    /// The workspace's category; `None`: uncategorised.
    pub category: Option<CategoryId>,
    /// 0 first; past the end: last.
    pub position: u32,
}

/// A change to a channel's settings (`conversation.update_channel`, slice
/// 5.3): what is set changes, the rest stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelChange {
    pub channel: ChannelId,
    /// The rules of [`super::channels::channel_name`].
    pub name: Option<String>,
    /// At most [`super::channels::TOPIC_MAX`] characters; empty clears it.
    pub topic: Option<String>,
    /// Where to move it (needs `manage_channels`).
    pub place: Option<ChannelPlace>,
    /// One of [`limits::SLOWMODE_CHOICES`] (0: off).
    pub slowmode_seconds: Option<u32>,
}

impl ChannelChange {
    /// A change to `channel` that changes nothing yet.
    #[must_use]
    pub fn of(channel: ChannelId) -> Self {
        Self {
            channel,
            name: None,
            topic: None,
            place: None,
            slowmode_seconds: None,
        }
    }

    /// Checked by the contract's rules, the server's own (who may change
    /// what is the server's to say).
    ///
    /// # Errors
    /// The first field that breaks its rule, in the server's words.
    pub fn check(&self) -> Result<(), &'static str> {
        if let Some(name) = &self.name {
            wire::channel_name(name)?;
        }
        if let Some(topic) = &self.topic
            && topic.trim().chars().count() > wire::TOPIC_MAX
        {
            return Err(wire::TOPIC_TOO_LONG);
        }
        if let Some(seconds) = self.slowmode_seconds
            && !limits::SLOWMODE_CHOICES.contains(&seconds)
        {
            return Err(limits::BAD_SLOWMODE);
        }
        Ok(())
    }
}

/// Where a channel is now, after a move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedChannel {
    pub channel: ChannelId,
    /// `None`: uncategorised.
    pub category: Option<CategoryId>,
    pub position: i32,
}

/// A channel's settings changed (`conversation.channel_updated`, and the
/// answer to changing them): its name, topic and slow mode now, and where
/// every channel a move shifted now is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelUpdate {
    pub workspace: WorkspaceId,
    pub channel: ChannelId,
    pub name: String,
    pub topic: String,
    /// Empty without a move.
    pub places: Vec<PlacedChannel>,
    /// 0: off.
    pub slowmode_seconds: u32,
}

/// A channel archived (`conversation.channel_archived`, and the answer to
/// archiving it): it leaves every list; its messages are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelGone {
    pub workspace: WorkspaceId,
    pub channel: ChannelId,
}

/// A channel's details (`conversation.fetch_channel_details`, slice 5.4):
/// the right panel's About, who is in it and who made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelDetails {
    /// As the person sees it (joined, may post, how many are in it).
    pub channel: Channel,
    /// Its maker's name; empty when their profile is gone.
    pub created_by_name: String,
    /// The person may rename it, set its topic and archive it.
    pub can_manage: bool,
    /// Everyone in the workspace is in it: `members` is empty.
    pub everyone: bool,
    /// Otherwise who is in it, at most [`limits::DETAILS_MEMBERS_MAX`]
    /// (the channel's `member_count` is the whole number).
    pub members: Vec<PersonId>,
    /// Slow mode: the earliest the person may post here again (Unix ms);
    /// `None`: now.
    pub next_post_at_ms: Option<i64>,
}

/// A channel browser's query (`conversation.browse_channels`): part of the
/// name, trimmed.
///
/// # Errors
/// [`limits::BROWSE_QUERY_TOO_LONG`].
pub fn browse_query(raw: &str) -> Result<&str, &'static str> {
    let query = raw.trim();
    if query.chars().count() > limits::BROWSE_QUERY_MAX {
        return Err(limits::BROWSE_QUERY_TOO_LONG);
    }
    Ok(query)
}

/// The switcher's channel query (`conversation.search_channels`), as the
/// server matches it (trimmed, `#` dropped, lower case); empty finds
/// nothing.
///
/// # Errors
/// [`limits::SEARCH_TOO_LONG`].
pub fn search_query(raw: &str) -> Result<String, &'static str> {
    wire::search::query(raw)
}

/// How well a switcher query (as [`search_query`] gives it) matches a
/// channel named `name` with `topic`, the server's ranking (12.1): lower is
/// better, `None` not at all. The quick switcher ranks what it has loaded
/// with it (a DM or a person by their name, with their username as the
/// topic), so its first results and the server's agree.
#[must_use]
pub fn search_rank(name: &str, topic: &str, query: &str) -> Option<u8> {
    wire::search::rank(name, topic, query)
}

#[cfg(test)]
mod tests;
