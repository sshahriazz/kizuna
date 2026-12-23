//! Threads (slices 9.3, 9.4) and forums (9.5), as the server answers them
//! (C21). A thread is made under a message the mock person may reply to,
//! once; its maker follows it, and the message has it from then on
//! (`messaging.thread_started`, C22). A forum's posts are made by their
//! first message (messaging's sending, C22); a test may add one at once
//! ([`MockBackend::add_forum_post`]). Replies are messaging's.

use kizuna_contract_conversation::{forums, threads};

use super::MockBackend;
use super::directory::{forbidden, invalid, is_admin};
use super::messaging::new_id;
use crate::backend::{
    ApiError, ChannelId, ChannelKind, ChatMessage, ConversationReply, ErrorCode, FollowedThread,
    FollowedThreads, ForumPage, ForumPost, ForumPostChange, ForumPostUpdated, ForumQuery, ForumTag,
    ForumTagId, ForumTags, LastMessage, MessageId, MessageKind, Push, TagDraft, Thread,
    ThreadFollowing, ThreadStart, ThreadsQuery, conversation::check_tags,
};
use crate::mock::ME_ID;

/// A forum's tags and posts.
#[derive(Debug, Clone, Default)]
pub(super) struct Forum {
    pub(super) tags: Vec<ForumTag>,
    pub(super) posts: Vec<ForumPost>,
}

fn not_found(why: &str) -> ApiError {
    ApiError::new(ErrorCode::NotFound, why)
}

impl MockBackend {
    /// `conversation.create_thread`: the thread under `message`, made if
    /// there is none.
    pub(super) fn create_thread(
        &mut self,
        channel: ChannelId,
        message: MessageId,
    ) -> Result<ConversationReply, ApiError> {
        let Some((w, _, may_post)) = self.visible(channel) else {
            return Err(forbidden(threads::CANT_REPLY));
        };
        if !may_post {
            return Err(forbidden(threads::CANT_REPLY));
        }
        let workspace = w.id;
        let root = self
            .log(channel)
            .iter()
            .find(|m| m.id == message)
            .cloned()
            .ok_or_else(|| not_found(threads::NO_SUCH_ROOT))?;
        if !matches!(root.kind, MessageKind::Text(_)) {
            return Err(invalid(threads::NOT_THREADABLE));
        }
        if let Some(thread) = self
            .talk
            .threads
            .iter()
            .find(|t| t.channel == channel && t.root == Some(message))
        {
            return Ok(ConversationReply::Thread(thread.clone()));
        }
        let thread = Thread {
            id: new_id(&mut self.rng),
            channel,
            root: Some(message),
            workspace: Some(workspace),
            created_by: Some(ME_ID),
            created_at_ms: self.now_ms,
            following: true,
        };
        self.talk.threads.push(thread.clone());
        // A new channel: no starting history; the message has it now.
        self.log.entry(thread.id).or_default();
        // The root changed (it has a thread now): a change, for resync.
        let seq = self.next_seq(channel);
        self.kept.changes.push((channel, seq, message));
        let id = thread.id;
        self.amend(channel, message, |m| m.thread = Some(id));
        if self.subscribed.contains(&channel) {
            self.fresh.push(Push::ThreadStarted(ThreadStart {
                channel,
                message,
                thread: id,
                seq,
            }));
        }
        Ok(ConversationReply::Thread(thread))
    }

    /// The roots among `messages` of the threads the mock person follows
    /// (G107: a page's `followed`, as the server reads it).
    pub(super) fn followed_among(&self, messages: &[ChatMessage]) -> Vec<MessageId> {
        let mut roots: Vec<MessageId> = messages
            .iter()
            .filter(|m| {
                m.thread.is_some_and(|thread| {
                    self.talk
                        .threads
                        .iter()
                        .any(|t| t.id == thread && t.following)
                })
            })
            .map(|m| m.id)
            .collect();
        roots.dedup();
        roots
    }

    /// `conversation.set_thread_following`: the same again changes
    /// nothing.
    pub(super) fn set_following(
        &mut self,
        thread: ChannelId,
        following: bool,
    ) -> Result<ConversationReply, ApiError> {
        let t = self
            .talk
            .threads
            .iter_mut()
            .find(|t| t.id == thread)
            .ok_or_else(|| not_found(threads::NO_SUCH_THREAD))?;
        t.following = following;
        Ok(ConversationReply::ThreadFollowing(ThreadFollowing {
            thread,
            following,
        }))
    }

    /// `conversation.fetch_followed_threads`: the threads followed, newest
    /// first (no replies in the mock: when each was made).
    pub(super) fn followed_threads(&mut self, query: &ThreadsQuery) -> ConversationReply {
        let mut rows: Vec<Thread> = self
            .talk
            .threads
            .iter()
            .filter(|t| t.following)
            .filter(|t| query.workspace.is_none() || t.workspace == query.workspace)
            .cloned()
            .collect();
        rows.sort_by_key(|t| std::cmp::Reverse((t.created_at_ms, t.id)));
        if let Some(before) = query.before {
            rows.retain(|t| (t.created_at_ms, t.id) < before);
        }
        let limit = match query.limit {
            0 => threads::FOLLOWED_PAGE_DEFAULT,
            n => n.min(threads::FOLLOWED_PAGE_MAX),
        };
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let more = rows.len() > limit;
        rows.truncate(limit);
        let threads = rows
            .into_iter()
            .map(|thread| {
                let root = thread.root.and_then(|id| {
                    self.log(thread.channel)
                        .iter()
                        .find(|m| m.id == id)
                        .map(|m| LastMessage {
                            id: m.id,
                            author: m.author_id,
                            text: m.text().unwrap_or_default().to_owned(),
                            created_at_ms: m.created_at_ms,
                            unreadable: false,
                        })
                });
                FollowedThread {
                    activity_ms: thread.created_at_ms,
                    thread,
                    reply_count: 0,
                    last_reply_at_ms: 0,
                    recent_authors: Vec::new(),
                    last_message_seq: 0,
                    last_read_seq: 0,
                    unread: false,
                    root,
                }
            })
            .collect();
        ConversationReply::FollowedThreads(FollowedThreads {
            threads,
            more,
            unread_count: 0,
        })
    }

    /// `conversation.fetch_threads` (G86): those of `asked` in a channel
    /// the mock person can see, forum posts too.
    pub(super) fn threads_by_id(&self, asked: &[ChannelId]) -> Result<ConversationReply, ApiError> {
        if asked.len() > threads::FETCH_THREADS_MAX {
            return Err(invalid(threads::TOO_MANY_THREADS));
        }
        let posts = self
            .talk
            .forums
            .values()
            .flat_map(|f| f.posts.iter().map(|p| &p.thread));
        Ok(ConversationReply::Threads(
            self.talk
                .threads
                .iter()
                .chain(posts)
                .filter(|t| asked.contains(&t.id) && self.visible(t.channel).is_some())
                .cloned()
                .collect(),
        ))
    }

    /// A forum the mock person can see, its workspace's admin or not.
    fn forum(&mut self, channel: ChannelId) -> Result<(bool, &mut Forum), ApiError> {
        let none = || not_found(forums::NO_SUCH_FORUM);
        let (w, c, _) = self.visible(channel).ok_or_else(none)?;
        if c.kind != ChannelKind::Forum {
            return Err(none());
        }
        let admin = is_admin(w);
        Ok((admin, self.talk.forums.entry(channel).or_default()))
    }

    /// `conversation.fetch_forum_posts`: pinned first, then by the sort.
    /// A tag the forum hasn't matches nothing (as the server's: C32).
    pub(super) fn forum_posts(
        &mut self,
        query: &ForumQuery,
    ) -> Result<ConversationReply, ApiError> {
        let (_, forum) = self.forum(query.forum)?;
        let mut posts: Vec<&ForumPost> = forum
            .posts
            .iter()
            .filter(|p| query.tags.is_empty() || p.tags.iter().any(|t| query.tags.contains(t)))
            .collect();
        let at = |p: &ForumPost| p.cursor(query.sort);
        posts.sort_by_key(|p| std::cmp::Reverse(at(p).order()));
        if let Some(after) = query.after {
            posts.retain(|p| at(p).order() < after.order());
        }
        let limit = match query.limit {
            0 => forums::FORUM_PAGE_DEFAULT,
            n => n.min(forums::FORUM_PAGE_MAX),
        };
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let next = (posts.len() > limit)
            .then(|| posts.get(limit.saturating_sub(1)).map(|p| at(p)))
            .flatten();
        Ok(ConversationReply::ForumPosts(ForumPage {
            posts: posts.into_iter().take(limit).cloned().collect(),
            tags: forum.tags.clone(),
            next,
        }))
    }

    /// `conversation.set_forum_tags`: the forum's tags, whole; one left out
    /// comes off its posts.
    pub(super) fn set_forum_tags(
        &mut self,
        channel: ChannelId,
        drafts: &[TagDraft],
    ) -> Result<ConversationReply, ApiError> {
        let (admin, _) = self.forum(channel)?;
        if !admin {
            return Err(forbidden(forums::NO_MANAGE_FORUM));
        }
        check_tags(drafts).map_err(invalid)?;
        let mut made = Vec::with_capacity(drafts.len());
        for (position, d) in (0..).zip(drafts) {
            let (name, emoji) = forums::tag(&d.name, &d.emoji).map_err(invalid)?;
            let id = match d.id {
                Some(id) => id,
                None => new_id(&mut self.rng),
            };
            made.push(ForumTag {
                id,
                channel,
                name,
                emoji,
                position,
            });
        }
        let (_, forum) = self.forum(channel)?;
        if drafts
            .iter()
            .filter_map(|d| d.id)
            .any(|id| !forum.tags.iter().any(|t| t.id == id))
        {
            return Err(invalid(forums::NO_SUCH_TAG));
        }
        forum.tags.clone_from(&made);
        for post in &mut forum.posts {
            post.tags.retain(|t| made.iter().any(|m| m.id == *t));
        }
        Ok(ConversationReply::ForumTags(ForumTags {
            forum: channel,
            tags: made,
        }))
    }

    /// `conversation.update_forum_post`: its author or a manager; a pin
    /// only a manager.
    pub(super) fn update_forum_post(
        &mut self,
        change: &ForumPostChange,
    ) -> Result<ConversationReply, ApiError> {
        let none = || not_found(forums::NO_SUCH_POST);
        let channel = self
            .talk
            .forums
            .iter()
            .find(|(_, f)| f.posts.iter().any(|p| p.thread.id == change.post))
            .map(|(c, _)| *c)
            .ok_or_else(none)?;
        let now_ms = self.now_ms;
        let (admin, forum) = self.forum(channel)?;
        let order: Vec<ForumTagId> = forum.tags.iter().map(|t| t.id).collect();
        let post = forum
            .posts
            .iter_mut()
            .find(|p| p.thread.id == change.post)
            .ok_or_else(none)?;
        let author = post.thread.created_by == Some(ME_ID);
        if (!admin && !author) || (change.pinned.is_some() && !admin) {
            return Err(forbidden(forums::CANT_CHANGE_POST));
        }
        change.check().map_err(invalid)?;
        if let Some(tags) = &change.tags
            && tags.iter().any(|t| !order.contains(t))
        {
            return Err(invalid(forums::NO_SUCH_TAG));
        }
        if let Some(title) = &change.title {
            post.title = forums::post_title(title).map_err(invalid)?;
        }
        if let Some(tags) = &change.tags {
            post.tags = order.iter().filter(|t| tags.contains(t)).copied().collect();
        }
        if let Some(pinned) = change.pinned {
            post.pinned_at_ms = pinned.then_some(now_ms);
        }
        Ok(ConversationReply::ForumPostUpdated(ForumPostUpdated {
            forum: channel,
            post: change.post,
            title: post.title.clone(),
            tags: post.tags.clone(),
            pinned_at_ms: post.pinned_at_ms,
        }))
    }

    /// Tests: a post by the mock person titled `title` in `forum` (a forum
    /// channel they can see), without a first message. Its thread's id;
    /// `None` if `forum` isn't one.
    pub fn add_forum_post(&mut self, forum: ChannelId, title: &str) -> Option<ChannelId> {
        let (w, c, _) = self.visible(forum)?;
        if c.kind != ChannelKind::Forum {
            return None;
        }
        let workspace = w.id;
        let id = new_id(&mut self.rng);
        let now_ms = self.now_ms;
        self.talk
            .forums
            .entry(forum)
            .or_default()
            .posts
            .push(ForumPost {
                thread: Thread {
                    id,
                    channel: forum,
                    root: None,
                    workspace: Some(workspace),
                    created_by: Some(ME_ID),
                    created_at_ms: now_ms,
                    following: true,
                },
                title: title.to_owned(),
                tags: Vec::new(),
                pinned_at_ms: None,
                reply_count: 0,
                last_activity_ms: now_ms,
                votes: 0,
                recent_authors: Vec::new(),
                last_message_seq: 1,
                first: None,
            });
        Some(id)
    }
}
