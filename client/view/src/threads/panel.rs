//! A thread's panel (9.3; the sample's thread pane): its header's words
//! ([`PanelModel`]: where it is, how many replies, whether you follow it)
//! and its root message leading the replies ([`RootModel`], with the
//! replies' count for the divider under it). The replies are the thread's
//! own channel, a [`crate::ChannelModel`] of their own.
//!
//! **The reply count** comes from the best that is known: the replies
//! themselves once all of them are loaded (kept live while open) and no
//! older than the root's thread summary, else that summary (a page of its
//! channel, a push, or the root fetched on its own), a forum post's head,
//! the inbox's row. Unknown, the panel says only where the thread is
//! (never a wrong "0 replies").

use std::sync::Arc;

use kizuna_client_core::backend::{ChannelId, ForumPost, MessageId, MessageKind};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::Single;

use super::{ThreadRef, listed, place, root_message, words};
use crate::channel::{Calendar, ChannelArgs, ChannelRow, Minute, lone_row};
use crate::{ViewModel, Window};

/// Which thread, and the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelArgs {
    pub open: ThreadRef,
    /// A forum post's title and replies as last known (S16): what the
    /// header says while the forums store doesn't show the post (another
    /// filter or sort, or opened from the threads inbox).
    pub post: Option<PostHead>,
    /// The wall clock's minute, the host's: the root's time.
    pub now: Minute,
    pub calendar: Arc<Calendar>,
}

/// A forum post's title and reply count, as its thread's header says them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostHead {
    pub title: String,
    pub reply_count: u32,
}

impl PostHead {
    /// `post`'s.
    #[must_use]
    pub fn of(post: &ForumPost) -> Self {
        Self {
            title: post.title.clone(),
            reply_count: post.reply_count,
        }
    }
}

/// A thread's panel header, and the composer's option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelModel {
    pub open: ThreadRef,
    /// "Thread"; a forum post's title (S16, the sample's post pane).
    pub title: String,
    /// "#design · 12 replies".
    pub place_line: String,
    /// The composer's option to send a reply to the channel too ("Also
    /// send to #design"); `None` in a forum post (a forum takes posts
    /// only).
    pub also_send: Option<String>,
    /// You follow the thread (its replies count as unread, it is in your
    /// threads inbox); `None` while not known.
    pub following: Option<bool>,
    /// A forum post's title and replies as the forums store has them now
    /// (`None` while it doesn't show the post): the host keeps them as
    /// [`PanelArgs::post`], the last known.
    pub post: Option<PostHead>,
}

impl ViewModel for PanelModel {
    type Args = PanelArgs;

    fn topics(_engine: &Engine, args: &PanelArgs) -> Vec<Topic> {
        // The reply count: the channel's thread summaries, else the
        // inbox's row, else a forum post's (no root: the forum's), else the
        // replies loaded; the place: the workspace's channels; following:
        // the threads.
        let open = args.open;
        let mut topics = vec![
            Topic::Messages(open.channel),
            Topic::Messages(open.thread),
            Topic::Threads,
        ];
        topics.extend(open.workspace.map(Topic::Channels));
        if open.root.is_none() {
            topics.push(Topic::Forum(open.channel));
        }
        topics
    }

    fn build(engine: &Engine, args: &PanelArgs) -> Self {
        let open = args.open;
        let place = place(engine, open.workspace, open.channel);
        // A post's, from whichever forum the store shows it in.
        let post = open
            .root
            .is_none()
            .then(|| engine.forums().post(open.thread))
            .flatten()
            .map(PostHead::of);
        let head = post.as_ref().or(args.post.as_ref());
        let count = reply_count(engine, &open, head);
        let following = engine
            .threads()
            .following(open.thread)
            .or_else(|| engine.thread(open.thread).map(|t| t.following));
        Self {
            open,
            title: head.map_or_else(|| words::THREAD.to_owned(), |p| p.title.clone()),
            place_line: words::place_line(place.as_deref(), count),
            // Only a forum post's thread has no root.
            also_send: open
                .root
                .is_some()
                .then(|| words::also_send(place.as_deref())),
            following,
            post,
        }
    }
}

/// How many replies thread `open` has, from the best that is known (the
/// module's note); `head`: a forum post's, when it is one.
fn reply_count(engine: &Engine, open: &ThreadRef, head: Option<&PostHead>) -> Option<u32> {
    // A message's thread with every reply loaded (kept live while it is open): they are the
    // count, the deleted ones aside, unless the root's summary is newer than them (a window
    // restored from before a relaunch, not caught up yet); else what the summary, the post's
    // head or the inbox's row last said. (A forum post's channel opens with the post itself:
    // its head says.)
    let summary = open.root.and_then(|root| engine.messages().thread(root));
    let whole = open
        .root
        .and(engine.messages().window(open.thread))
        .and_then(|window| {
            let whole = window.is_loaded() && !window.more_before() && window.at_latest();
            let newer = summary.is_some_and(|s| s.last_message_seq > window.last_seq());
            (whole && !newer).then(|| {
                let n = window
                    .messages()
                    .iter()
                    .filter(|m| !matches!(m.kind, MessageKind::Deleted))
                    .count();
                u32::try_from(n).unwrap_or(u32::MAX)
            })
        });
    whole
        .or_else(|| summary.map(|summary| summary.reply_count))
        .or_else(|| head.map(|p| p.reply_count))
        .or_else(|| listed(engine, open.thread).map(|row| row.reply_count))
}

/// A thread's root over its replies, as its channel's list draws it (the
/// first of a group, without its thread line); `None` when it is gone or
/// not loaded (neither the channel's window, the originals quoted, a fetch
/// of it, nor the inbox has it: [`RootModel::fetch`] says to ask for it;
/// [`RootModel::failed`], that the last ask failed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootModel {
    pub root: Option<ChannelRow>,
    /// The divider under it: "12 replies" (`None`: not known yet).
    pub replies: Option<String>,
    /// The root isn't loaded anywhere and may be asked for: fetch it on its
    /// own ([`kizuna_client_engine::Intent::FetchMessage`]; the store asks
    /// once at a time). `None` while it failed (Try again asks) or is gone.
    pub fetch: Option<(ChannelId, MessageId)>,
    /// The last ask for the root failed: a Try again in its place (it is
    /// asked anew by itself once the connection is back).
    pub failed: Option<(ChannelId, MessageId)>,
}

impl ViewModel for RootModel {
    type Args = PanelArgs;

    fn topics(_engine: &Engine, args: &PanelArgs) -> Vec<Topic> {
        // The root: the channel's window, else the inbox's row; its row
        // as the channel's model reads it (names, you, the workspace's
        // channels and roles); a failed fetch is asked anew once the
        // connection is back.
        let open = args.open;
        let mut topics = vec![
            Topic::Messages(open.channel),
            Topic::Messages(open.thread),
            Topic::Threads,
            Topic::People,
            Topic::Connection,
        ];
        if let Some(ws) = open.workspace {
            topics.extend([Topic::Channels(ws), Topic::Access(ws)]);
        }
        topics
    }

    fn build(engine: &Engine, args: &PanelArgs) -> Self {
        let open = args.open;
        let read_in = ChannelArgs {
            channel: open.channel,
            workspace: open.workspace,
            window: Window::default(),
            now: args.now,
            calendar: Arc::clone(&args.calendar),
        };
        let root = root_message(engine, &open);
        let missing = match (open.root, &root) {
            (Some(message), None) => Some((open.channel, message)),
            _ => None,
        };
        let single = missing.and_then(|(_, message)| engine.messages().single(message));
        let fetch = missing.filter(|_| single.is_none());
        let failed = missing.filter(|_| single == Some(Single::Failed));
        Self {
            root: root.map(|m| lone_row(engine, &read_in, &m)),
            replies: reply_count(engine, &open, args.post.as_ref())
                .map(crate::channel::words::replies),
            fetch,
            failed,
        }
    }
}
