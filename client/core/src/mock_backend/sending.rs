//! Sending as the server does (6.1, 7.2, 9.3, 9.5, 10.4): once per command
//! id, checked, sequenced, then pushed to the subscribers with the head;
//! the mock person's copies, pushed or read, name the send's key (O7).
//! A reply's original must be in the channel and comes with its push; a
//! thread reply moves its summary on and may go to the channel too; a
//! forum takes a new post's first message only; files go only if begun
//! in the channel, ready and not sent yet (then the words may be left
//! out, F-C24); formatted words are checked and kept as the server does
//! (F-C31, `formatting::checked`: a plain one as plain text); slow mode
//! and held words
//! (a test's word filter) apply in a workspace, not to its managers (the
//! mock person is an Admin of the workspaces they make: held and slowed
//! sends happen in others').

use std::time::Duration;

use kizuna_contract_conversation::forums;
use kizuna_contract_messaging::formatting;

use super::MockBackend;
use super::directory::{forbidden, invalid};
use super::keeping::no_message;
use super::messaging::new_id;
use crate::backend::media::limits as media_limits;
use crate::backend::messaging::limits;
use crate::backend::{
    ApiError, Body, ChannelId, ChatMessage, CommandId, ErrorCode, Formatted, ForumPost,
    HeldMessage, HeldStatus, IdempotencyKey, LastMessage, MessageKind, MessagingReply, NewPost,
    PersonId, Push, SendOptions, Thread, ThreadSummary, WorkspaceId, messages,
};
use crate::mock::ME_ID;

impl MockBackend {
    /// `messaging.send_message`: `text` in `channel`, with `options`.
    pub(super) fn send_message(
        &mut self,
        id: CommandId,
        channel: ChannelId,
        text: &str,
        options: &SendOptions,
    ) -> Result<MessagingReply, ApiError> {
        if let Some(reply) = self.sent.get(&id) {
            return Ok(reply.clone());
        }
        let body = kept_body(text, options.formatted.as_ref(), !options.files.is_empty())?;
        let text = body.text().to_owned();
        options.check().map_err(invalid)?;
        let place = match self.place(channel) {
            Some(p) if p.may_post => p,
            _ => return Err(forbidden(messages::CANNOT_POST)),
        };
        match (place.forum, options.new_post.is_some()) {
            (true, false) => return Err(invalid(forums::START_A_POST)),
            (false, true) => return Err(invalid(forums::NOT_A_FORUM)),
            _ => {}
        }
        // The server's word for any file that can't go (`attach_in`).
        if !self.sendable(channel, &options.files) {
            return Err(invalid(media_limits::NOT_READY));
        }
        // Slow mode and held words: a workspace's, not for its managers.
        let screened = !place.manages && place.workspace.is_some();
        let slow_ms = i64::from(place.slowmode_seconds) * 1_000;
        let slowed = screened && slow_ms > 0;
        if slowed
            && let Some(last) = self.kept.last_post.get(&channel)
            && self.now_ms - last < slow_ms
        {
            let wait = u64::try_from(last + slow_ms - self.now_ms).unwrap_or(1);
            return Err(ApiError::new(ErrorCode::RateLimited, limits::SLOWED)
                .with_retry_after(Duration::from_millis(wait)));
        }
        let quoted = match options.reply_to {
            Some(original) => Some(self.message(channel, original).ok_or_else(no_message)?),
            None => None,
        };
        let held = screened.then(|| self.listed_word(&text)).flatten();
        if let (Some(word), Some(workspace)) = (held, place.workspace) {
            // A post's title and tags can't wait for review.
            if options.new_post.is_some() {
                return Err(invalid(limits::BLOCKED));
            }
            let reply = self.hold(workspace, channel, text, options, word);
            self.sent.insert(id, reply.clone());
            return Ok(reply);
        }
        let target = match &options.new_post {
            Some(post) => self.start_post(channel, place.workspace, post)?,
            None => channel,
        };
        let kind = MessageKind::Text(body);
        // The message carries its files as the server's does (11.1).
        let attachments = self.attachments_of(&options.files);
        let message = self.post(target, place.workspace, kind, |m| {
            m.reply_to = options.reply_to;
            m.attachments = attachments;
        });
        self.attach(&options.files, message.id, message.created_at_ms);
        // The mock person's copy names the send (O7).
        let key = key_of(id);
        self.kept.send_keys.insert(message.id, key);
        let mut mine = message.clone();
        mine.send_key = Some(key);
        self.deliver(&mine, place.workspace, quoted);
        if options.new_post.is_some() {
            self.first_of_post(channel, &message);
        }
        if let Some(thread) = &place.thread {
            self.replied_in(thread, &message, options.also_to_channel);
        }
        if slowed {
            self.kept.last_post.insert(channel, self.now_ms);
        }
        let reply = MessagingReply::MessageSent {
            id: message.id,
            seq: message.seq,
            created_at_ms: message.created_at_ms,
            channel: target,
            next_post_at_ms: slowed.then_some(self.now_ms + slow_ms),
        };
        self.sent.insert(id, reply.clone());
        Ok(reply)
    }

    /// `list` as the mock person reads it (a page, a resync): the messages
    /// their sends wrote name those sends' keys (O7).
    pub(super) fn with_send_keys(&self, mut list: Vec<ChatMessage>) -> Vec<ChatMessage> {
        for m in &mut list {
            m.send_key = self.kept.send_keys.get(&m.id).copied();
        }
        list
    }

    /// Writes a message by the mock person in `channel`, `change` made to
    /// it first.
    pub(super) fn post(
        &mut self,
        channel: ChannelId,
        workspace: Option<WorkspaceId>,
        kind: MessageKind,
        change: impl FnOnce(&mut ChatMessage),
    ) -> ChatMessage {
        let written = self.write(channel, ME_ID, kind);
        let message = self.amend(channel, written.id, change).unwrap_or(written);
        if workspace.is_none()
            && let Some(dm) = self.talk.dms.iter_mut().find(|d| d.channel == channel)
        {
            dm.last_seq = message.seq;
            dm.activity_ms = message.created_at_ms;
            dm.last_message = Some(LastMessage {
                id: message.id,
                author: message.author_id,
                text: message.text().unwrap_or_default().to_owned(),
                created_at_ms: message.created_at_ms,
                unreadable: false,
            });
        }
        message
    }

    /// Pushes `message` to the subscribers (this connection, if it is
    /// one), with the original it quotes, and the channel's head to the
    /// members.
    pub(super) fn deliver(
        &mut self,
        message: &ChatMessage,
        workspace: Option<WorkspaceId>,
        quoted: Option<ChatMessage>,
    ) {
        let channel = message.channel_id;
        if self.subscribed.contains(&channel) {
            self.fresh.push(Push::MessagePosted(
                Box::new(message.clone()),
                quoted.map(Box::new),
            ));
        }
        let head = self.head(channel, workspace);
        self.fresh.push(Push::ChannelHeadAdvanced(head));
    }

    /// A reply in `thread`: its summary (or its post) moves on, and a copy
    /// goes to its channel if asked (a thread under a message only).
    fn replied_in(&mut self, thread: &Thread, message: &ChatMessage, also_to_channel: bool) {
        let now_ms = self.now_ms;
        if let Some(post) = self
            .talk
            .forums
            .get_mut(&thread.channel)
            .and_then(|f| f.posts.iter_mut().find(|p| p.thread.id == thread.id))
        {
            post.reply_count += 1;
            post.last_activity_ms = now_ms;
            post.last_message_seq = message.seq;
            recent(&mut post.recent_authors, message.author_id);
            return;
        }
        let Some(root) = thread.root else {
            return;
        };
        let summary = self
            .kept
            .summaries
            .entry(thread.id)
            .or_insert_with(|| ThreadSummary {
                thread: thread.id,
                channel: thread.channel,
                root,
                reply_count: 0,
                last_reply_at_ms: 0,
                recent_authors: Vec::new(),
                last_message_seq: 0,
            });
        summary.reply_count += 1;
        summary.last_reply_at_ms = now_ms;
        summary.last_message_seq = message.seq;
        recent(&mut summary.recent_authors, message.author_id);
        let summary = summary.clone();
        if self.subscribed.contains(&thread.channel) {
            self.fresh.push(Push::ThreadUpdated(summary));
        }
        if also_to_channel {
            let kind = message.kind.clone();
            let from = thread.id;
            let copy = self.post(thread.channel, thread.workspace, kind, |m| {
                m.from_thread = Some(from);
            });
            self.deliver(&copy, thread.workspace, None);
        }
    }

    /// A new post in `forum` titled and tagged as `post` says: its thread's
    /// id (its first message goes there).
    fn start_post(
        &mut self,
        forum: ChannelId,
        workspace: Option<WorkspaceId>,
        post: &NewPost,
    ) -> Result<ChannelId, ApiError> {
        let title = forums::post_title(&post.title).map_err(invalid)?;
        let order: Vec<_> = self
            .talk
            .forums
            .get(&forum)
            .map(|f| f.tags.iter().map(|t| t.id).collect())
            .unwrap_or_default();
        if post.tags.iter().any(|t| !order.contains(t)) {
            return Err(invalid(forums::NO_SUCH_TAG));
        }
        let id = new_id(&mut self.rng);
        let now_ms = self.now_ms;
        let made = ForumPost {
            thread: Thread {
                id,
                channel: forum,
                root: None,
                workspace,
                created_by: Some(ME_ID),
                created_at_ms: now_ms,
                following: true,
            },
            title,
            tags: order
                .into_iter()
                .filter(|t| post.tags.contains(t))
                .collect(),
            pinned_at_ms: None,
            reply_count: 0,
            last_activity_ms: now_ms,
            votes: 0,
            recent_authors: vec![ME_ID],
            last_message_seq: 1,
            first: None,
        };
        self.talk.forums.entry(forum).or_default().posts.push(made);
        // A new channel: no starting history.
        self.log.entry(id).or_default();
        Ok(id)
    }

    /// `message` started its post in `forum`: the post's preview, and the
    /// forum's subscribers hear of the post.
    fn first_of_post(&mut self, forum: ChannelId, message: &ChatMessage) {
        let Some(post) = self.talk.forums.get_mut(&forum).and_then(|f| {
            f.posts
                .iter_mut()
                .find(|p| p.thread.id == message.channel_id)
        }) else {
            return;
        };
        post.last_message_seq = message.seq;
        post.first = Some(LastMessage {
            id: message.id,
            author: message.author_id,
            text: message.text().unwrap_or_default().to_owned(),
            created_at_ms: message.created_at_ms,
            unreadable: false,
        });
        let made = post.clone();
        if self.subscribed.contains(&forum) {
            self.fresh.push(Push::ForumPostCreated(Box::new(made)));
        }
    }

    /// Holds `text` for review (10.4): nobody sees it until a moderator
    /// approves it.
    fn hold(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        text: String,
        options: &SendOptions,
        word: String,
    ) -> MessagingReply {
        let held = HeldMessage {
            id: new_id(&mut self.rng),
            workspace,
            channel,
            author: ME_ID,
            text: Some(text),
            reply_to: options.reply_to,
            matched: word,
            status: HeldStatus::Pending,
            held_at_ms: self.now_ms,
            decided_by: None,
            decided_at_ms: None,
            reason: String::new(),
            message: None,
        };
        let reply = MessagingReply::MessageHeld {
            id: held.id,
            created_at_ms: held.held_at_ms,
        };
        self.kept.held.push(held);
        reply
    }
}

/// The words of a send or an edit as the server keeps them
/// (`formatting::checked`, F-C31): `text`, or `formatted` (its blocks, as
/// the protocol sends them) checked by the formatting rules and kept
/// formatted unless plain; `may_be_empty`: a send with files.
///
/// # Errors
/// `INVALID_ARGUMENT` with the rule's words.
pub(super) fn kept_body(
    text: &str,
    formatted: Option<&Formatted>,
    may_be_empty: bool,
) -> Result<Body, ApiError> {
    let asked = kizuna_contract_messaging::Body {
        text: text.to_owned(),
        rich: formatted.map(Formatted::rich),
    };
    let checked = formatting::checked(Some(&asked), may_be_empty).map_err(invalid)?;
    Ok(match (checked.rich, formatted) {
        (Some(_), Some(formatted)) => formatted.body(),
        _ => Body::plain(checked.text),
    })
}

/// The idempotency key command `id` goes with
/// ([`Backend::key`](crate::backend::Backend::key)): the mock keeps each
/// send by its id.
pub(super) fn key_of(id: CommandId) -> IdempotencyKey {
    IdempotencyKey(u128::from(id).to_be_bytes())
}

/// `author` first among the last few writers, at most the contract's
/// number, each once.
fn recent(authors: &mut Vec<PersonId>, author: PersonId) {
    authors.retain(|a| *a != author);
    authors.insert(0, author);
    authors.truncate(limits::RECENT_AUTHORS_MAX);
}
