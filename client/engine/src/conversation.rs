//! Conversation (C21): a channel's settings, joining, leaving and hiding,
//! its details, the channels two people share, search, DMs and groups,
//! threads and forums. The intents, and what the backend's events do to
//! the DMs, threads and forums stores.

use kizuna_client_core::backend::conversation::{browse_query, group_people, limits, search_query};
use kizuna_client_core::backend::{
    BackendError, ChannelChange, ChannelId, CommandId, ConversationReply, DmQuery, ForumPostChange,
    ForumQuery, MessageId, MessagingReply, Moment, NewPost, PersonId, Push, Refusal, Reply,
    TagDraft, ThreadFollowing, ThreadsQuery, WorkspaceId,
};

use crate::{Engine, Outcome, Topic, requests};

/// What the person (or the app) wants of conversation (C21). An answer
/// that is the reply itself (details, search, browsing) comes as its
/// [`crate::Notice::Replied`]; the stores keep what the rest changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationIntent {
    /// Change a channel's name, topic, place or slow mode, checked by the
    /// contract's rules ([`Outcome::Refused`] if one breaks); the list has
    /// it once answered.
    UpdateChannel { change: ChannelChange },
    /// Archive `channel` (its managers; not the default channel): off the
    /// list once answered.
    ArchiveChannel { channel: ChannelId },
    /// Every channel of `workspace` the person can see, joined or not,
    /// whose name has `query` (the channel browser).
    BrowseChannels {
        workspace: WorkspaceId,
        query: String,
    },
    /// Join `channel` (a team's); in the list once answered.
    JoinChannel { channel: ChannelId },
    /// Leave `channel` (a team's, or a private one); off the list once
    /// answered.
    LeaveChannel { channel: ChannelId },
    /// Hide `channel` from a community's sidebar, or show it again.
    HideChannel { channel: ChannelId, hidden: bool },
    /// `channel`'s details (the right panel's About and members).
    FetchChannelDetails { channel: ChannelId },
    /// The channels of `workspace` the person shares with `person`.
    FetchCommonChannels {
        workspace: WorkspaceId,
        person: PersonId,
    },
    /// Channels matching `query` (the quick switcher), in `workspace` or
    /// every one.
    SearchChannels {
        query: String,
        workspace: Option<WorkspaceId>,
        limit: u32,
    },
    /// The DM (or group) with exactly `people`, made if there is none; in
    /// the list once answered.
    OpenDm { people: Vec<PersonId> },
    /// The DMs list's first page; from then on fetched again on every
    /// signed-in connection.
    FetchDms,
    /// The DMs list's next page; unchanged if there is no more.
    FetchMoreDms,
    /// DMs found by a participant's or a group's name (not kept).
    SearchDms { query: String, limit: u32 },
    /// Add `people` to group `channel`.
    AddToGroupDm {
        channel: ChannelId,
        people: Vec<PersonId>,
    },
    /// Name group `channel` (empty removes the name).
    RenameGroupDm { channel: ChannelId, name: String },
    /// Leave group `channel`: off the list once answered.
    LeaveGroupDm { channel: ChannelId },
    /// The thread under `message` in `channel`, made if there is none.
    CreateThread {
        channel: ChannelId,
        message: MessageId,
    },
    /// Open `thread`'s replies beside the open channel (the right panel,
    /// 9.3): its window is loaded and subscribed, and the open channel
    /// stays open (unlike [`crate::Intent::OpenChannel`]).
    OpenThread { thread: ChannelId },
    /// Follow `thread`, or stop.
    SetThreadFollowing { thread: ChannelId, following: bool },
    /// Find `thread` by its own channel, followed or not, whatever a
    /// lookup said before (the person is opening something in it; G86):
    /// [`Engine::thread_lookup`] says how that goes, [`Topic::Threads`]
    /// when it changes.
    LookUpThread { thread: ChannelId },
    /// The threads inbox's first page, for `workspace` or every one; from
    /// then on fetched again on every signed-in connection not resumed.
    FetchFollowedThreads { workspace: Option<WorkspaceId> },
    /// The threads inbox's next page; unchanged if there is no more.
    FetchMoreFollowedThreads,
    /// Every thread the inbox has loaded with new replies read up to its
    /// newest (the threads inbox's Mark all read): as
    /// [`crate::ReadStateIntent::MarkRead`] for each; unchanged if none
    /// has new replies.
    MarkFollowedThreadsRead,
    /// A forum's first page in `query`'s sort and filter (its `after` and
    /// `limit` unused); fetched again on every signed-in connection not
    /// resumed.
    FetchForumPosts { query: ForumQuery },
    /// `forum`'s next page; unchanged if there is no more.
    FetchMoreForumPosts { forum: ChannelId },
    /// The new post being written in `forum`: its title and tags as its
    /// panel closes, kept on this device for when it opens again (its words
    /// are the forum's draft); `None` once it went. Never sent.
    KeepNewPost {
        forum: ChannelId,
        post: Option<NewPost>,
    },
    /// Set `forum`'s tags, whole and in order (its managers). Refused,
    /// never queued, while they aren't known as they are on the server
    /// ([`Engine::can_set_forum_tags`]).
    SetForumTags {
        forum: ChannelId,
        tags: Vec<TagDraft>,
    },
    /// Change a post's title, tags or pin.
    UpdateForumPost { change: ForumPostChange },
}

/// Checked here and refused: `why`, the contract's words.
fn refused(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.to_owned()))
}

impl Engine {
    /// [`crate::Intent::Conversation`].
    pub(crate) fn conversation(&mut self, intent: ConversationIntent, now: Moment) -> Outcome {
        use ConversationIntent as I;
        match intent {
            I::UpdateChannel { change } => match change.check() {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::update_channel(change), now),
            },
            I::ArchiveChannel { channel } => self.ask(requests::archive_channel(channel), now),
            I::BrowseChannels { workspace, query } => match browse_query(&query) {
                Err(why) => refused(why),
                Ok(_) => self.ask(requests::browse_channels(workspace, query), now),
            },
            I::JoinChannel { channel } => self.ask(requests::join_channel(channel), now),
            I::LeaveChannel { channel } => self.ask(requests::leave_channel(channel), now),
            I::HideChannel { channel, hidden } => {
                self.ask(requests::hide_channel(channel, hidden), now)
            }
            I::FetchChannelDetails { channel } => self.ask(requests::channel_details(channel), now),
            I::FetchCommonChannels { workspace, person } => {
                self.ask(requests::common_channels(workspace, person), now)
            }
            I::SearchChannels {
                query,
                workspace,
                limit,
            } => match search_query(&query) {
                Err(why) => refused(why),
                Ok(_) => self.ask(requests::search_channels(query, workspace, limit), now),
            },
            I::OpenDm { people } => match group_people(&people, self.me_id()) {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::open_dm(people), now),
            },
            I::FetchDms => Outcome::Sent(self.fetch_dms(DmQuery::default(), now)),
            I::FetchMoreDms => match self.dms.next_page() {
                Some(query) if !self.dms.fetching() => Outcome::Sent(self.fetch_dms(query, now)),
                _ => Outcome::Unchanged,
            },
            I::SearchDms { query, limit } => {
                let query = DmQuery {
                    query,
                    limit,
                    after: None,
                };
                match query.check() {
                    Err(why) => refused(why),
                    Ok(()) => self.ask(requests::fetch_dms(query), now),
                }
            }
            I::AddToGroupDm { channel, people } => self.add_to_group(channel, people, now),
            I::RenameGroupDm { channel, name } => match limits::group_name(&name) {
                Err(why) => refused(why),
                Ok(_) => self.ask(requests::rename_group_dm(channel, name), now),
            },
            I::LeaveGroupDm { channel } => self.ask(requests::leave_group_dm(channel), now),
            I::CreateThread { channel, message } => {
                self.ask(requests::create_thread(channel, message), now)
            }
            I::OpenThread { thread } => self.open_thread(thread, now),
            I::SetThreadFollowing { thread, following } => {
                self.ask(requests::set_thread_following(thread, following), now)
            }
            I::LookUpThread { thread } => self.look_up_thread(thread),
            I::FetchFollowedThreads { workspace } => {
                let query = ThreadsQuery {
                    workspace,
                    ..ThreadsQuery::default()
                };
                Outcome::Sent(self.fetch_threads(query, now))
            }
            I::FetchMoreFollowedThreads => match self.threads.next_page() {
                Some(query) if !self.threads.fetching() => {
                    Outcome::Sent(self.fetch_threads(query, now))
                }
                _ => Outcome::Unchanged,
            },
            I::MarkFollowedThreadsRead => self.mark_threads_read(now),
            I::FetchForumPosts { query } => {
                let query = ForumQuery {
                    after: None,
                    ..query
                };
                Outcome::Sent(self.fetch_forum(query, now))
            }
            I::FetchMoreForumPosts { forum } => match self.forums.next_page(forum) {
                Some(query) if !self.forums.fetching(forum) => {
                    Outcome::Sent(self.fetch_forum(query, now))
                }
                _ => Outcome::Unchanged,
            },
            I::KeepNewPost { forum, post } => {
                // Nobody's are never kept: the next person would see them.
                self.forums
                    .keep_unsent(forum, post.filter(|_| self.me_id().is_some()));
                Outcome::Done
            }
            I::SetForumTags { forum, tags } => self.set_forum_tags(forum, tags, now),
            I::UpdateForumPost { change } => match change.check() {
                Err(why) => refused(why),
                Ok(()) => self.ask(requests::update_forum_post(change), now),
            },
        }
    }

    /// [`ConversationIntent::AddToGroupDm`]: someone besides the person,
    /// and no more than a group holds (when the list has the group).
    fn add_to_group(&mut self, channel: ChannelId, people: Vec<PersonId>, now: Moment) -> Outcome {
        let me = self.me_id();
        let mut added: Vec<PersonId> = people.iter().copied().filter(|p| Some(*p) != me).collect();
        added.sort();
        added.dedup();
        if added.is_empty() {
            return refused(limits::NOBODY_TO_ADD);
        }
        if let Some(group) = self.dms.get(channel) {
            let mut all = group.participants.clone();
            all.extend(added);
            all.sort();
            all.dedup();
            if all.len() + 1 > limits::GROUP_DM_PEOPLE_MAX {
                return refused(limits::TOO_MANY_PEOPLE);
            }
        }
        self.ask(requests::add_to_group_dm(channel, people), now)
    }

    /// Sends `conversation.fetch_dms` for the list's page `query`; its id.
    pub(crate) fn fetch_dms(&mut self, query: DmQuery, now: Moment) -> CommandId {
        let next = query.after.is_some();
        let id = self.send(requests::fetch_dms(query), now);
        if self.dms.asked(id, next) {
            self.topics.mark(Topic::Dms);
        }
        id
    }

    /// Sends `conversation.fetch_followed_threads` for the inbox's page
    /// `query`; its id.
    pub(crate) fn fetch_threads(&mut self, query: ThreadsQuery, now: Moment) -> CommandId {
        let id = self.send(requests::followed_threads(query), now);
        let before = self.threads.clone();
        self.threads.asked(id, &query);
        if self.threads != before {
            self.topics.mark(Topic::Threads);
        }
        id
    }

    /// [`ConversationIntent::MarkFollowedThreadsRead`]: each loaded inbox
    /// row with new replies, read up to its newest (the row's, or its
    /// head's if newer).
    fn mark_threads_read(&mut self, now: Moment) -> Outcome {
        let marks: Vec<(ChannelId, u64)> = self
            .threads
            .inbox()
            .iter()
            .filter(|row| self.followed_thread_unread(row))
            .map(|row| {
                let id = row.thread.id;
                let head = self.messages.head(id).map_or(0, |h| h.last_message_seq);
                (id, head.max(row.last_message_seq))
            })
            .collect();
        let mut moved = false;
        for (channel, seq) in marks {
            moved |= self.read_states.mark(channel, seq, now);
        }
        if moved {
            self.topics.mark(Topic::ReadStates);
        }
        crate::done(moved)
    }

    /// Sends `conversation.fetch_forum_posts` for `query`; its id.
    pub(crate) fn fetch_forum(&mut self, query: ForumQuery, now: Moment) -> CommandId {
        let forum = query.forum;
        let id = self.send(requests::forum_posts(query.clone()), now);
        let before = self.forums.clone();
        self.forums.asked(id, &query);
        if self.forums != before {
            self.topics.mark(Topic::Forum(forum));
        }
        id
    }

    /// Command `id`'s answer, for the DMs, threads and forums stores.
    pub(crate) fn conversation_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) {
        if self.dms.replied(id, result) {
            self.topics.mark(Topic::Dms);
            self.follow_dms();
        }
        self.thread_looked_up(id, result);
        let mut threads = self.threads.replied(id, result);
        match result {
            // Posting follows (9.3), and the server sends no push for it: a thread looked up
            // says so too.
            Ok(Reply::Messaging(MessagingReply::MessageSent { channel, .. })) => {
                threads |= self.thread_lookups.followed(ThreadFollowing {
                    thread: *channel,
                    following: true,
                });
            }
            // Whether you follow the threads a page carries (G107).
            Ok(Reply::Messaging(reply)) => threads |= self.threads.paged(reply),
            // The toggle's answer: a thread looked up says so too.
            Ok(Reply::Conversation(ConversationReply::ThreadFollowing(f))) => {
                threads |= self.thread_lookups.followed(*f);
            }
            _ => {}
        }
        if threads {
            self.topics.mark(Topic::Threads);
        }
        if let Some(forum) = self.forums.replied(id, result) {
            self.tags_heard();
            self.topics.mark(Topic::Forum(forum));
        }
        match result {
            Ok(Reply::Conversation(ConversationReply::ChannelArchived(gone))) => {
                self.forget_forum(gone.channel);
                self.forget_channels(&[gone.channel], now);
            }
            // A group left: its window and what this device kept of it go.
            Ok(Reply::Conversation(ConversationReply::LeftDm { channel })) => {
                self.forget_channels(&[*channel], now);
            }
            _ => {}
        }
        self.refetch_stale(now);
    }

    /// Something the server pushed, for the DMs, threads and forums
    /// stores.
    pub(crate) fn conversation_pushed(&mut self, push: &Push, now: Moment) {
        if self.dms.pushed(push) {
            self.topics.mark(Topic::Dms);
            self.follow_dms();
        }
        let mut threads = self.threads.pushed(push);
        if let Push::ThreadFollowing(f) = push {
            // From another device: a thread looked up says so too.
            threads |= self.thread_lookups.followed(*f);
        }
        if threads {
            self.topics.mark(Topic::Threads);
        }
        if let Some(forum) = self.forums.pushed(push) {
            self.topics.mark(Topic::Forum(forum));
        }
        match push {
            Push::ChannelArchived(gone) => {
                self.forget_forum(gone.channel);
                self.forget_channels(&[gone.channel], now);
            }
            Push::DmLeft { channel } => self.forget_channels(&[*channel], now),
            _ => {}
        }
        self.refetch_stale(now);
    }

    /// A signed-in connection opened: the DMs, the threads inbox and the
    /// forums asked for start from the server's first pages again (until
    /// then, changes to their tags may have been missed).
    pub(crate) fn conversation_welcomed(&mut self, now: Moment) {
        self.forums.tags_missed(&[]);
        if self.dms.wanted() {
            self.fetch_dms(DmQuery::default(), now);
        }
        if self.threads.wanted() {
            self.fetch_threads(self.threads.first_page(), now);
        }
        let forums: Vec<ForumQuery> = self
            .forums
            .forums()
            .filter_map(|f| self.forums.first_page(f))
            .collect();
        for query in forums {
            self.fetch_forum(query, now);
        }
    }

    /// Forgets the DMs, the threads and the forums (someone else, or
    /// nobody, is signed in).
    pub(crate) fn forget_conversation(&mut self) {
        if *self.dms() != Default::default() {
            self.dms.clear();
            self.topics.mark(Topic::Dms);
            self.follow_dms();
        }
        if *self.threads() != Default::default() {
            self.threads.clear();
            self.topics.mark(Topic::Threads);
        }
        self.thread_lookups.clear();
        for forum in self.forums.clear() {
            self.topics.mark(Topic::Forum(forum));
        }
    }

    /// The DM list changed (S8): the names of the people in it, and of
    /// each newest message's author, are wanted; the presence of the
    /// person in each 1:1 DM is watched (a group shows faces, no dot),
    /// newest first.
    pub(crate) fn follow_dms(&mut self) {
        let mut faces: Vec<PersonId> = Vec::new();
        for dm in self.dms.list() {
            for person in &dm.participants {
                self.people.want(*person);
            }
            if let Some(last) = &dm.last_message {
                self.people.want(last.author);
            }
            if !dm.group {
                faces.extend(dm.participants.iter().copied());
            }
        }
        if self.presences.watch_dms(&faces) {
            // Whose presence goes; the set goes at the next poll.
            self.topics.mark(Topic::Presence);
        }
    }

    /// A list missing something new is fetched again (its first page),
    /// once the fetch on its way (if any) is answered; a forum whose filter
    /// lost a tag, at once.
    fn refetch_stale(&mut self, now: Moment) {
        if !self.dms.fetching() && self.dms.take_stale() {
            self.fetch_dms(DmQuery::default(), now);
        }
        if !self.threads.fetching() && self.threads.take_stale() {
            self.fetch_threads(self.threads.first_page(), now);
        }
        for query in self.forums.wanted() {
            self.fetch_forum(query, now);
        }
    }

    /// Forum `channel` was archived: forgotten.
    fn forget_forum(&mut self, channel: ChannelId) {
        if self.forums.forget(channel) {
            self.topics.mark(Topic::Forum(channel));
        }
    }
}
