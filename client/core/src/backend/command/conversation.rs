//! Conversation's commands and replies: a workspace's channels and
//! categories, a channel's settings, joining and details, DMs, threads
//! and forums.

use super::{Command, Reply};
use crate::backend::{
    Category, CategoryId, Channel, ChannelChange, ChannelDetails, ChannelGone, ChannelId,
    ChannelKind, ChannelUpdate, Dm, DmPage, DmQuery, FollowedThreads, ForumPage, ForumPostChange,
    ForumPostUpdated, ForumQuery, ForumTags, MessageId, PersonId, TagDraft, Thread,
    ThreadFollowing, ThreadsQuery, WorkspaceChannels, WorkspaceId,
};

/// What the app asks conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationCommand {
    /// `workspace`'s channels the person can see and its categories
    /// (`conversation.fetch_channels`, slice 5.1; a member).
    FetchChannels { workspace: WorkspaceId },
    /// Make a channel in `workspace` (`conversation.create_channel`; needs
    /// `create_channels`). `name` is checked as
    /// [`channels::channel_name`](crate::backend::channels::channel_name)
    /// checks it; `category` is a category's id (`None`: uncategorised);
    /// only [`ChannelKind::is_offered`] kinds are made; `topic` may be
    /// empty. A private one (5.2) starts with its maker and `members`
    /// (members of the workspace, at most
    /// [`PRIVATE_MEMBERS_MAX`](kizuna_contract_conversation::PRIVATE_MEMBERS_MAX);
    /// C20), who post in it; a public one ignores them.
    CreateChannel {
        workspace: WorkspaceId,
        name: String,
        kind: ChannelKind,
        category: Option<CategoryId>,
        private: bool,
        topic: String,
        members: Vec<PersonId>,
    },
    /// Make a category in `workspace` (`conversation.create_category`;
    /// needs `manage_channels`, Admins). `name` as
    /// [`channels::category_name`](crate::backend::channels::category_name).
    CreateCategory {
        workspace: WorkspaceId,
        name: String,
    },
    /// Change a channel's name, topic, place or slow mode
    /// (`conversation.update_channel`, slice 5.3).
    UpdateChannel(ChannelChange),
    /// Archive a channel (`conversation.archive_channel`; not the default
    /// one).
    ArchiveChannel { channel: ChannelId },
    /// Every channel of `workspace` the person can see, joined or not, by
    /// name (`conversation.browse_channels`, slice 5.2): the browser.
    BrowseChannels {
        workspace: WorkspaceId,
        query: String,
    },
    /// Put a channel in the person's sidebar (`conversation.join_channel`;
    /// a team's list).
    JoinChannel { channel: ChannelId },
    /// Take it out (`conversation.leave_channel`; not the default one).
    LeaveChannel { channel: ChannelId },
    /// Hide a channel from the sidebar, or show it again
    /// (`conversation.hide_channel`; a community's list).
    HideChannel { channel: ChannelId, hidden: bool },
    /// A channel's details (`conversation.fetch_channel_details`, slice
    /// 5.4).
    FetchChannelDetails { channel: ChannelId },
    /// The channels of `workspace` both the person and `person` can see
    /// (`conversation.fetch_common_channels`, slice 3.4).
    FetchCommonChannels {
        workspace: WorkspaceId,
        person: PersonId,
    },
    /// Channels whose name matches, best first
    /// (`conversation.search_channels`, slice 12.1): `workspace`'s, or
    /// (`None`) every workspace's.
    SearchChannels {
        query: String,
        workspace: Option<WorkspaceId>,
        limit: u32,
    },
    /// The DM with `people` (one: a DM; more: a group), made if there is
    /// none (`conversation.open_dm`, slices 9.1, 9.2).
    OpenDm { people: Vec<PersonId> },
    /// A page of the person's DMs (`conversation.fetch_dms`).
    FetchDms(DmQuery),
    /// Add people to a group DM (`conversation.add_to_group_dm`).
    AddToGroupDm {
        channel: ChannelId,
        people: Vec<PersonId>,
    },
    /// Name a group DM; empty removes the name
    /// (`conversation.rename_group_dm`).
    RenameGroupDm { channel: ChannelId, name: String },
    /// Leave a group DM (`conversation.leave_group_dm`).
    LeaveGroupDm { channel: ChannelId },
    /// The thread under `message` of `channel`, made if there is none
    /// (`conversation.create_thread`, slice 9.3).
    CreateThread {
        channel: ChannelId,
        message: MessageId,
    },
    /// Follow a thread, or stop (`conversation.set_thread_following`).
    SetThreadFollowing { thread: ChannelId, following: bool },
    /// A page of the threads inbox (`conversation.fetch_followed_threads`,
    /// slice 9.4).
    FetchFollowedThreads(ThreadsQuery),
    /// Threads by their own channels, followed or not
    /// (`conversation.fetch_threads`, G86; at most
    /// [`crate::backend::conversation::limits::FETCH_THREADS_MAX`]).
    FetchThreads { threads: Vec<ChannelId> },
    /// A page of a forum's posts (`conversation.fetch_forum_posts`, slice
    /// 9.5).
    FetchForumPosts(ForumQuery),
    /// A forum's tags, whole (`conversation.set_forum_tags`; its managers).
    SetForumTags {
        forum: ChannelId,
        tags: Vec<TagDraft>,
    },
    /// A post's title, tags or pin (`conversation.update_forum_post`).
    UpdateForumPost(ForumPostChange),
}

/// Conversation's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationReply {
    /// A workspace's channels and categories
    /// ([`ConversationCommand::FetchChannels`]).
    Channels(WorkspaceChannels),
    /// The channel just made ([`ConversationCommand::CreateChannel`]).
    ChannelCreated(Channel),
    /// The category just made ([`ConversationCommand::CreateCategory`]).
    CategoryCreated(Category),
    /// The channel's settings now ([`ConversationCommand::UpdateChannel`]).
    ChannelUpdated(ChannelUpdate),
    /// The channel archived ([`ConversationCommand::ArchiveChannel`]).
    ChannelArchived(ChannelGone),
    /// The browser's channels, by name
    /// ([`ConversationCommand::BrowseChannels`]).
    Browsed {
        workspace: WorkspaceId,
        channels: Vec<Channel>,
    },
    /// The channel as the person sees it now: joined, left or hidden
    /// ([`ConversationCommand::JoinChannel`], `LeaveChannel`,
    /// `HideChannel`).
    Membership(Channel),
    /// A channel's details ([`ConversationCommand::FetchChannelDetails`]),
    /// boxed: the largest answer by far, kept out of every event's size.
    Details(Box<ChannelDetails>),
    /// The channels in common, in the sidebar's order
    /// ([`ConversationCommand::FetchCommonChannels`]).
    CommonChannels(Vec<ChannelId>),
    /// Channels found, best first ([`ConversationCommand::SearchChannels`]).
    ChannelMatches(Vec<Channel>),
    /// The DM opened, or the group changed ([`ConversationCommand::OpenDm`],
    /// `AddToGroupDm`, `RenameGroupDm`).
    Dm(Dm),
    /// A page of DMs ([`ConversationCommand::FetchDms`]).
    Dms(DmPage),
    /// The group DM left ([`ConversationCommand::LeaveGroupDm`]; the server
    /// answers with nothing more).
    LeftDm { channel: ChannelId },
    /// The thread ([`ConversationCommand::CreateThread`]).
    Thread(Thread),
    /// Whether the person follows it now
    /// ([`ConversationCommand::SetThreadFollowing`]).
    ThreadFollowing(ThreadFollowing),
    /// A page of the threads inbox
    /// ([`ConversationCommand::FetchFollowedThreads`]).
    FollowedThreads(FollowedThreads),
    /// Those of the threads asked for that the person may see now, in no
    /// order ([`ConversationCommand::FetchThreads`]).
    Threads(Vec<Thread>),
    /// A page of posts ([`ConversationCommand::FetchForumPosts`]).
    ForumPosts(ForumPage),
    /// The forum's tags now ([`ConversationCommand::SetForumTags`]).
    ForumTags(ForumTags),
    /// The post now ([`ConversationCommand::UpdateForumPost`]).
    ForumPostUpdated(ForumPostUpdated),
}

impl From<ConversationCommand> for Command {
    fn from(command: ConversationCommand) -> Self {
        Self::Conversation(command)
    }
}

impl From<ConversationReply> for Reply {
    fn from(reply: ConversationReply) -> Self {
        Self::Conversation(reply)
    }
}
