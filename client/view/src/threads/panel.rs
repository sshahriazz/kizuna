//! A thread's panel (9.3; the sample's thread pane): its header's words
//! ([`PanelModel`]) and its root message over the replies
//! ([`RootModel`]). The replies are the thread's own channel, a
//! [`crate::ChannelModel`] of their own.

use std::sync::Arc;

use kizuna_client_engine::{Engine, Topic};

use super::{ThreadRef, listed, place, root_message, words};
use crate::channel::{Calendar, ChannelArgs, ChannelRow, Minute, lone_row};
use crate::{ViewModel, Window};

/// Which thread, and the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelArgs {
    pub open: ThreadRef,
    /// The wall clock's minute, the host's: the root's time.
    pub now: Minute,
    pub calendar: Arc<Calendar>,
}

/// A thread's panel header, and the composer's option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelModel {
    pub open: ThreadRef,
    /// "#design · 12 replies".
    pub place_line: String,
    /// The composer's option to send a reply to the channel too ("Also
    /// send to #design").
    pub also_send: String,
}

impl ViewModel for PanelModel {
    type Args = PanelArgs;

    fn topics(_engine: &Engine, args: &PanelArgs) -> Vec<Topic> {
        // The reply count: the channel's thread summaries, else the
        // inbox's row; the place: the workspace's channels.
        let open = args.open;
        let mut topics = vec![Topic::Messages(open.channel), Topic::Threads];
        topics.extend(open.workspace.map(Topic::Channels));
        topics
    }

    fn build(engine: &Engine, args: &PanelArgs) -> Self {
        let open = args.open;
        let place = place(engine, open.workspace, open.channel);
        let reply_count = open
            .root
            .and_then(|root| engine.messages().thread(root))
            .map(|summary| summary.reply_count)
            .or_else(|| listed(engine, open.thread).map(|row| row.reply_count))
            .unwrap_or(0);
        Self {
            open,
            place_line: words::place_line(place.as_deref(), reply_count),
            also_send: words::also_send(place.as_deref()),
        }
    }
}

/// A thread's root over its replies, as its channel's list draws it (the
/// first of a group, without its thread line); `None` when it is gone or
/// not loaded (neither the channel's window nor the inbox has it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootModel {
    pub root: Option<ChannelRow>,
}

impl ViewModel for RootModel {
    type Args = PanelArgs;

    fn topics(_engine: &Engine, args: &PanelArgs) -> Vec<Topic> {
        // The root: the channel's window, else the inbox's row; its row
        // as the channel's model reads it (names, you, the workspace's
        // channels and roles).
        let open = args.open;
        let mut topics = vec![
            Topic::Messages(open.channel),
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
        Self {
            root: root_message(engine, &open).map(|m| lone_row(engine, &read_in, &m)),
        }
    }
}
