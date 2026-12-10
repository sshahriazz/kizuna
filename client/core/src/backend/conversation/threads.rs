//! Threads (slices 9.3, 9.4): a thread is a channel under one message of
//! its channel, with its own seq and read state. Who follows it is
//! conversation's; its replies go through messaging.

use super::LastMessage;
use crate::backend::{ChannelId, MessageId, PersonId, WorkspaceId};

/// A thread (`conversation.create_thread`'s answer; a forum post's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    /// The thread's own channel: send, read and mark read with it.
    pub id: ChannelId,
    /// The channel it is in.
    pub channel: ChannelId,
    /// The message it is under; `None` for a forum post.
    pub root: Option<MessageId>,
    /// `None`: in a DM or group DM.
    pub workspace: Option<WorkspaceId>,
    pub created_by: Option<PersonId>,
    pub created_at_ms: i64,
    /// The person follows it (its replies count as unread; it is in their
    /// threads inbox).
    pub following: bool,
}

/// Whether the person follows a thread (the catalog's `ChannelMember`, as
/// a thread's follower; `conversation.channel_member_updated`, and the
/// answer to following or not).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadFollowing {
    pub thread: ChannelId,
    pub following: bool,
}

/// Which followed threads `conversation.fetch_followed_threads` asks for:
/// newest activity first, a page at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ThreadsQuery {
    /// `None`: every workspace's and the DMs'; else that workspace's and
    /// the DMs'.
    pub workspace: Option<WorkspaceId>,
    /// The next page: the previous page's last row's activity and id.
    pub before: Option<(i64, ChannelId)>,
    /// 0: the server's page; at most
    /// [`super::limits::FOLLOWED_PAGE_MAX`].
    pub limit: u32,
}

/// A row of the threads inbox (9.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedThread {
    pub thread: Thread,
    /// Its summary: how many replies, the last one's time, who replied
    /// (newest first).
    pub reply_count: u32,
    pub last_reply_at_ms: i64,
    pub recent_authors: Vec<PersonId>,
    /// Its head and where the person has read it.
    pub last_message_seq: u64,
    pub last_read_seq: u64,
    pub unread: bool,
    pub activity_ms: i64,
    /// The message it is under, opened; `None` when it is gone.
    pub root: Option<LastMessage>,
}

/// A page of the threads inbox.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FollowedThreads {
    pub threads: Vec<FollowedThread>,
    /// More after the last one.
    pub more: bool,
    /// How many of the followed threads asked for are unread (every page
    /// says).
    pub unread_count: u32,
}
