//! Threads (docs/04 §9.5 "Right panel", §9.8 "Card"; work-list S9;
//! catalog slices 9.3, 9.4): the threads inbox and a thread's panel, as
//! plain data.
//!
//! - **The threads inbox** ([`InboxModel`]): the threads the person
//!   follows, newest activity first, each a card ([`ThreadCard`]) with
//!   where it is, its root message (who, when, its words on one line), who
//!   replied and how many, and whether it has new replies; over them how
//!   many have new replies ("All caught up") and Mark all read. Loading,
//!   failed and empty states as docs/04 §9.8 has them.
//! - **A thread's panel**: its header's words ([`PanelModel`]: "Thread",
//!   where it is and how many replies, "#design · 12 replies") and its
//!   root message as a row ([`RootModel`]) over the replies (the thread's
//!   own channel, drawn as a channel's messages are).
//! - **Opening one**: a [`ThreadRef`] says which thread, where, and under
//!   which message.
//! - **Topics**: each model names its own ([`InboxModel`]'s depend on the
//!   rows: their heads and their workspaces' channels).
//! - **Words**: `words`, one place each.

mod badge;
mod inbox;
mod panel;
pub mod words;

#[cfg(test)]
mod tests;

use kizuna_client_core::backend::{
    ChannelId, ChatMessage, FollowedThread, LastMessage, MessageId, MessageKind, Thread,
    WorkspaceId,
};
use kizuna_client_engine::Engine;

pub use badge::ThreadsBadgeModel;
pub use inbox::{InboxArgs, InboxModel, InboxState, ThreadCard};
pub use panel::{PanelArgs, PanelModel, PostHead, RootModel, in_forum};

use crate::body::Body;

/// A thread to open: its own channel, the channel it is in, the message
/// it is under and that channel's workspace (`None`: a DM or group).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ThreadRef {
    pub thread: ChannelId,
    pub channel: ChannelId,
    pub root: Option<MessageId>,
    pub workspace: Option<WorkspaceId>,
}

impl ThreadRef {
    /// The thread a [`Thread`] (an inbox row's, a made one's) is.
    #[must_use]
    pub fn of(thread: &Thread) -> Self {
        Self {
            thread: thread.id,
            channel: thread.channel,
            root: thread.root,
            workspace: thread.workspace,
        }
    }
}

/// `channel`'s name with its "#" ("#design"), when `workspace`'s list has
/// it ([`kizuna_client_engine::Topic::Channels`]).
fn place(engine: &Engine, workspace: Option<WorkspaceId>, channel: ChannelId) -> Option<String> {
    let list = engine.channels().get(workspace?)?;
    list.channel(channel).map(|c| format!("#{}", c.name))
}

/// The thread's root as a message, from what is loaded: the channel's
/// window or the originals its replies quote
/// ([`kizuna_client_engine::Topic::Messages`] of the channel), else the
/// inbox row's ([`kizuna_client_engine::Topic::Threads`]). `None`: gone,
/// or not loaded anywhere.
fn root_message(engine: &Engine, open: &ThreadRef) -> Option<ChatMessage> {
    let root = open.root?;
    let messages = engine.messages();
    let loaded = messages
        .get(open.channel)
        .iter()
        .find(|m| m.id == root)
        .or_else(|| messages.quoted(root));
    if let Some(m) = loaded {
        return Some(m.clone());
    }
    let listed = listed(engine, open.thread)?;
    listed.root.as_ref().map(|r| from_listed(open.channel, r))
}

/// The inbox's row for `thread`, if it has one.
fn listed(engine: &Engine, thread: ChannelId) -> Option<&FollowedThread> {
    engine
        .threads()
        .inbox()
        .iter()
        .find(|r| r.thread.id == thread)
}

/// The inbox's root (its plain text, mentions as their tokens) as a
/// message of `channel`; its place in the channel isn't known (`seq` 0).
fn from_listed(channel: ChannelId, root: &LastMessage) -> ChatMessage {
    let kind = if root.unreadable {
        MessageKind::Unreadable
    } else {
        MessageKind::Text(Body::plain(root.text.clone()))
    };
    ChatMessage::new(channel, root.id, 0, root.author, kind, root.created_at_ms)
}
