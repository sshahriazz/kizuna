//! Where a notification or an alert happened, and what opening it shows: a
//! channel of a workspace, a thread under one of its messages, or a DM,
//! written as a row shows it ("#design", "Thread in #design", "Mei Chen")
//! and as a screen reader hears it ("in #design", "in a thread in #design",
//! "in your DM with Mei Chen"), the sample's words.
//!
//! - **Topics:** [`Topic::Channels`] of the workspace (a channel's name),
//!   [`Topic::Threads`] (a thread's channel), [`Topic::Dms`] and
//!   [`Topic::People`] (a DM's title).
//!
//! **Not in docs/04 yet:** "Thread" and "in a thread" when the thread's
//! channel isn't known, and "Direct message" / "in a direct message" for a
//! DM not known yet.

use kizuna_client_core::backend::{ChannelId, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};

/// What opening it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    /// A channel of `workspace`.
    Channel {
        workspace: WorkspaceId,
        channel: ChannelId,
    },
    /// The thread `thread` (its own channel) in `parent` (`workspace`
    /// `None`: a DM's thread).
    Thread {
        workspace: Option<WorkspaceId>,
        parent: ChannelId,
        thread: ChannelId,
    },
    /// A DM or group DM.
    Dm { channel: ChannelId },
}

impl Target {
    /// The conversation the message is in (read it up to there).
    #[must_use]
    pub const fn conversation(self) -> ChannelId {
        match self {
            Self::Channel { channel, .. } | Self::Dm { channel } => channel,
            Self::Thread { thread, .. } => thread,
        }
    }

    /// The workspace, if it is in one.
    #[must_use]
    pub const fn workspace(self) -> Option<WorkspaceId> {
        match self {
            Self::Channel { workspace, .. } => Some(workspace),
            Self::Thread { workspace, .. } => workspace,
            Self::Dm { .. } => None,
        }
    }
}

/// Where it happened, written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub target: Target,
    /// "#design", "Thread in #design", "Mei Chen" (empty: not known yet).
    pub shown: String,
    /// "in #design", "in a thread in #design", "in your DM with Mei Chen"
    /// (empty: not known yet).
    pub spoken: String,
}

/// The topics [`place`] reads for a conversation of `workspace`.
pub fn topics(workspace: Option<WorkspaceId>) -> impl Iterator<Item = Topic> {
    [Topic::Threads, Topic::Dms, Topic::People]
        .into_iter()
        .chain(workspace.map(Topic::Channels))
}

/// `channel`'s name in `workspace`'s list, if it is listed.
fn channel_name(engine: &Engine, workspace: WorkspaceId, channel: ChannelId) -> Option<String> {
    engine
        .channels()
        .get(workspace)?
        .channels
        .iter()
        .find(|c| c.id == channel)
        .map(|c| c.name.clone())
}

/// Where `channel` (of `workspace`; `None`: a DM's) is, as known now.
#[must_use]
pub fn place(engine: &Engine, workspace: Option<WorkspaceId>, channel: ChannelId) -> Place {
    if let Some(ws) = workspace
        && let Some(name) = channel_name(engine, ws, channel)
    {
        return Place {
            target: Target::Channel {
                workspace: ws,
                channel,
            },
            shown: format!("#{name}"),
            spoken: format!("in #{name}"),
        };
    }
    if let Some(thread) = engine.thread(channel) {
        let parent = thread
            .workspace
            .and_then(|ws| channel_name(engine, ws, thread.channel));
        let (shown, spoken) = match parent {
            Some(name) => (
                format!("Thread in #{name}"),
                format!("in a thread in #{name}"),
            ),
            None => ("Thread".to_owned(), "in a thread".to_owned()),
        };
        return Place {
            target: Target::Thread {
                workspace: thread.workspace,
                parent: thread.channel,
                thread: channel,
            },
            shown,
            spoken,
        };
    }
    match workspace {
        Some(workspace) => Place {
            // Its workspace's list isn't in yet: named once it is.
            target: Target::Channel { workspace, channel },
            shown: String::new(),
            spoken: String::new(),
        },
        None => {
            let (shown, spoken) = match dm_title(engine, channel) {
                Some(title) => (title.clone(), format!("in your DM with {title}")),
                None => (
                    "Direct message".to_owned(),
                    "in a direct message".to_owned(),
                ),
            };
            Place {
                target: Target::Dm { channel },
                shown,
                spoken,
            }
        }
    }
}

/// A DM's title: a group's name, else the others' names ("Mei Chen, Kai").
fn dm_title(engine: &Engine, channel: ChannelId) -> Option<String> {
    let dm = engine.dms().get(channel)?;
    if !dm.name.is_empty() {
        return Some(dm.name.clone());
    }
    let people = engine.people();
    let names: Vec<String> = dm.participants.iter().map(|p| people.name(*p)).collect();
    (!names.is_empty()).then(|| names.join(", "))
}
