//! Opening where a notification happened (G50, G86): from an OS
//! notification, the in-app one or an Inbox row to the conversation it is
//! in, or to a sentence saying why not. A click never lands in another
//! channel than its own.
//!
//! What it is about ([`Destination`]) is a conversation's id: a channel, a
//! thread's own channel or a DM's. Which of them, and in what channel, may
//! not be known here yet (the app just started, another workspace, a
//! thread this device doesn't follow), so [`Opening::step`] says each time
//! what is next: go ([`Step::Go`]), ask the server for one thing
//! ([`Step::Ask`], each asked once), wait for an answer on its way, or stop
//! and say why. The host asks again whenever one of [`Opening::topics`]
//! moves, and gives up after [`TOO_LONG_MS`] ([`words::OPEN_SLOW`]).
//!
//! - A channel is its workspace's list's to know: not in the list, it is a
//!   thread's (looked up by its id), or gone, or one the person left or was
//!   taken out of; the server answers the last three alike.
//! - What an earlier run kept opens at once, before the server has said
//!   anything; `settled` is false until it has, and the host keeps asking:
//!   a channel the person was taken out of meanwhile ends in the sentence,
//!   not in the workspace's default channel.
//! - Without a connection, what is known opens; the rest says so.

use kizuna_client_core::backend::{ChannelId, MessageId, Status, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::ThreadLookup;

use super::place::Target;
use super::words;

/// How long an opening waits on the server before it says so.
pub const TOO_LONG_MS: u64 = 10_000;

/// What a notification is about: a message of a conversation, as the
/// server names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Destination {
    /// `None`: a DM's.
    pub workspace: Option<WorkspaceId>,
    /// A channel's, a thread's own or a DM's.
    pub conversation: ChannelId,
    pub message: Option<MessageId>,
}

/// What is asked for on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Need {
    /// The workspace's channels.
    Channels(WorkspaceId),
    /// The DM list.
    Dms,
    /// Its next page.
    MoreDms,
    /// The thread with this channel, by its id.
    Thread(ChannelId),
}

/// What comes next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Open it. `settled`: the server has said so since signing in; else
    /// it is what an earlier run kept: open it, and keep asking.
    Go { target: Target, settled: bool },
    /// Ask for this, once.
    Ask(Need),
    /// Something asked for is on its way.
    Wait,
    /// It can't be opened: why, a sentence.
    Stop(String),
}

/// One opening, from the click to where it ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    to: Destination,
    /// What was asked for, each once (the DM list's pages by how many it
    /// had).
    asked: Vec<Need>,
    dms_at: Option<usize>,
}

/// `why` as the end of an opening.
fn stop(why: &str) -> Step {
    Step::Stop(why.to_owned())
}

/// The server's refusal of something asked for on the way.
fn failed(why: &str) -> Step {
    Step::Stop(words::open_failed(why))
}

impl Opening {
    #[must_use]
    pub const fn new(to: Destination) -> Self {
        Self {
            to,
            asked: Vec::new(),
            dms_at: None,
        }
    }

    #[must_use]
    pub const fn to(&self) -> Destination {
        self.to
    }

    /// What it reads, to step again when one moves.
    pub fn topics(&self) -> impl Iterator<Item = Topic> {
        [
            Topic::Connection,
            Topic::Workspaces,
            Topic::Threads,
            Topic::Dms,
        ]
        .into_iter()
        .chain(self.to.workspace.map(Topic::Channels))
    }

    /// What comes next, as the engine knows things now.
    #[must_use]
    pub fn step(&mut self, engine: &Engine) -> Step {
        let step = match self.to.workspace {
            Some(workspace) => self.in_workspace(engine, workspace),
            None => self.in_dms(engine),
        };
        match (step, engine.status()) {
            // Nothing asked for now would be answered.
            (Step::Ask(_) | Step::Wait, Status::Offline | Status::Failed) => {
                stop(words::OPEN_OFFLINE)
            }
            // Asked once there is a connection.
            (Step::Ask(_), Status::Connecting | Status::Reconnecting { .. })
            | (Step::Ask(_), Status::Suspended) => Step::Wait,
            (Step::Ask(need), Status::Connected { .. }) => {
                if need == Need::MoreDms {
                    self.dms_at = Some(engine.dms().list().len());
                } else {
                    self.asked.push(need);
                }
                Step::Ask(need)
            }
            (step, _) => step,
        }
    }

    fn has_asked(&self, need: Need) -> bool {
        self.asked.contains(&need)
    }

    /// In `workspace`: its list has the channel, or the thread's.
    fn in_workspace(&self, engine: &Engine, workspace: WorkspaceId) -> Step {
        let workspaces = engine.workspaces();
        if workspaces.get(workspace).is_none() {
            return match workspaces.error() {
                _ if workspaces.fetching() => Step::Wait,
                _ if workspaces.loaded() => stop(words::OPEN_NOT_IN_WORKSPACE),
                Some(why) => failed(why),
                None => Step::Wait,
            };
        }
        let channels = engine.channels();
        let need = Need::Channels(workspace);
        let settled = !channels.fetching(workspace) && channels.error(workspace).is_none();
        let Some(list) = channels.get(workspace) else {
            return match channels.error(workspace) {
                _ if channels.fetching(workspace) => Step::Wait,
                Some(why) if self.has_asked(need) => failed(why),
                _ => Step::Ask(need),
            };
        };
        let conversation = self.to.conversation;
        if list.channel(conversation).is_some() {
            let target = Target::Channel {
                workspace,
                channel: conversation,
            };
            return Step::Go { target, settled };
        }
        if let Some(thread) = engine.thread(conversation)
            && list.channel(thread.channel).is_some()
        {
            let target = Target::Thread {
                workspace: Some(workspace),
                parent: thread.channel,
                thread: conversation,
            };
            return Step::Go { target, settled };
        }
        if !settled && channels.fetching(workspace) {
            // The list an earlier run kept: the server's may have it.
            return Step::Wait;
        }
        // A thread not known here, or one whose channel isn't in the list
        // (left, or taken out of): the server says.
        self.looked_up(engine, |_| stop(words::OPEN_GONE))
            .unwrap_or_else(|| stop(words::OPEN_GONE))
    }

    /// A DM's, or a thread's in one.
    fn in_dms(&self, engine: &Engine) -> Step {
        let conversation = self.to.conversation;
        let dms = engine.dms();
        let settled = dms.loaded() && !dms.fetching();
        if dms.get(conversation).is_some() {
            let target = Target::Dm {
                channel: conversation,
            };
            return Step::Go { target, settled };
        }
        let thread_in = |parent: ChannelId| Target::Thread {
            workspace: None,
            parent,
            thread: conversation,
        };
        if let Some(thread) = engine.thread(conversation)
            && dms.get(thread.channel).is_some()
        {
            let target = thread_in(thread.channel);
            return Step::Go { target, settled };
        }
        if dms.fetching() {
            return Step::Wait;
        }
        if !dms.loaded() {
            return match dms.error() {
                Some(why) if self.has_asked(Need::Dms) => failed(why),
                _ => Step::Ask(Need::Dms),
            };
        }
        let found = self.looked_up(engine, |parent| Step::Go {
            // Its DM further down the list than what is loaded: the server
            // has just said the person is in it.
            target: thread_in(parent),
            settled: true,
        });
        if let Some(step) = found {
            return step;
        }
        // Not a thread: a DM quiet for long enough to be on a later page.
        if self.dms_at == Some(dms.list().len()) {
            return match dms.error() {
                Some(why) => failed(why),
                None => stop(words::OPEN_GONE),
            };
        }
        match dms.next_page() {
            Some(_) => Step::Ask(Need::MoreDms),
            None => stop(words::OPEN_GONE),
        }
    }

    /// The conversation looked up as a thread, by its id: what to do with
    /// its channel once found, `None` when the server knows no such thread
    /// the person can see.
    fn looked_up(&self, engine: &Engine, found: impl FnOnce(ChannelId) -> Step) -> Option<Step> {
        let conversation = self.to.conversation;
        let need = Need::Thread(conversation);
        if !self.has_asked(need) {
            return Some(Step::Ask(need));
        }
        match engine.thread_lookup(conversation) {
            ThreadLookup::Asking => Some(Step::Wait),
            ThreadLookup::Found(thread) => Some(found(thread.channel)),
            ThreadLookup::Failed(why) => Some(failed(why.message())),
            ThreadLookup::NotFound => None,
            // Forgotten meanwhile (signed out).
            ThreadLookup::NotAsked => Some(stop(words::OPEN_GONE)),
        }
    }
}
