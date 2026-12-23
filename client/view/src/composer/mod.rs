//! The composer (docs/04 §9.3 "Composer" and "Upload tile"; plan V3.2,
//! work-list S5): what the frame around the editor shows for one channel.
//!
//! The editor's own text is the host's (the kit's rich editor holds it);
//! this model is everything the engine knows around it:
//!
//! - the placeholder, which is also the field's name ("Message #design");
//! - the read-only strip, when you may read the channel but not post;
//! - the context bar in reply and edit modes ("Replying to Aiko Tanaka",
//!   "Editing message"), and whether the message it names is still here;
//! - the attachment tray: each upload's tile, its progress and failure;
//! - the status text: slow mode's countdown, or offline;
//! - whether a message may go now ([`ComposerModel::may_send`]) or be
//!   scheduled ([`ComposerModel::cannot_schedule`]), and your last message,
//!   for ↑ in an empty composer (§11.2).
//!
//! - **Topics:** [`Topic::Messages`] of the channel (its window, slow
//!   mode), [`Topic::Channels`] of its workspace (its name, whether you
//!   may post), [`Topic::People`] (the reply's author, who you are),
//!   [`Topic::Uploads`] and [`Topic::Connection`].
//! - **Time:** slow mode counts down from `now` in the arguments: the host
//!   passes the moment it draws at, once a second while it counts.
//!
//! Sending, editing and drafts are plain functions beside it: [`wire`]
//! (the editor's text as the engine's intents, and a message back as the
//! editor's text), [`draft`] (the draft as the engine keeps it) and
//! [`newest`] (this device's draft or the server's).

mod build;
pub mod draft;
pub mod members;
pub mod mentions;
pub mod newest;
pub mod schedule;
mod tiles;
pub mod wire;
pub mod words;

#[cfg(test)]
mod tests;

use std::time::Duration;

use kizuna_client_core::backend::{ChannelId, MessageId, Moment, PersonId, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::UploadId;

use crate::ViewModel;

/// How often slow mode's countdown is looked at again while it runs: often enough that the
/// whole seconds it shows ([`ComposerModel::slow_seconds`]) turn on time.
pub const COUNTDOWN_TICK: Duration = Duration::from_millis(250);

/// What the composer is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Mode {
    /// Writing a new message.
    #[default]
    Write,
    /// Writing a reply to this message.
    Reply(MessageId),
    /// Changing the words of this message of yours.
    Edit(MessageId),
}

/// Which channel, what the composer is doing, and when it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ComposerArgs {
    /// The channel's workspace; `None` for a direct message (S8), which no
    /// workspace's list holds.
    pub workspace: Option<WorkspaceId>,
    pub channel: ChannelId,
    pub mode: Mode,
    /// In edit mode, the channel of the message edited when it isn't this one: a thread's root,
    /// edited in the thread's composer, is in the thread's channel.
    pub edit_in: Option<ChannelId>,
    /// In reply mode, who wrote the message replied to, when that is known: the bar names them
    /// while the message isn't loaded here (a draft's reply, brought back).
    pub reply_author: Option<PersonId>,
    /// The moment slow mode counts down from.
    pub now: Moment,
}

/// The bar above the field in reply and edit modes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ContextBar {
    /// "Replying to " and the author's name, drawn apart (the name
    /// stronger); `label` is the two together, for screen readers.
    Reply { name: String, label: String },
    /// "Editing message".
    Edit { label: String },
}

impl ContextBar {
    /// What screen readers hear for the bar.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Reply { label, .. } | Self::Edit { label } => label,
        }
    }

    /// The bar's `x` ("Cancel reply", "Cancel editing").
    #[must_use]
    pub fn cancel_label(&self) -> &'static str {
        match self {
            Self::Reply { .. } => words::CANCEL_REPLY,
            Self::Edit { .. } => words::CANCEL_EDIT,
        }
    }
}

/// Where an upload tile is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TileState {
    /// On its way: how far, in thousandths (0 until its bytes go).
    Uploading { permille: u16 },
    /// In: it goes with the message.
    Ready,
    /// Given up on: why, in the server's words (the tile says
    /// [`words::UPLOAD_FAILED`] with "Try again").
    Failed { why: String },
}

/// One file in the attachment tray.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tile {
    /// For Remove and Try again (`MediaIntent::RemoveUpload`,
    /// `MediaIntent::RetryUpload`).
    pub id: UploadId,
    /// The file's name (the kit truncates it in the middle).
    pub name: String,
    /// Under the name: "1.2 of 4.8 MB", "PDF · 2.4 MB", or
    /// [`words::UPLOAD_FAILED`].
    pub detail: String,
    pub state: TileState,
    /// A picture (its tile shows `photo`, else `file`).
    pub image: bool,
    /// A picture's preview on this device (made as it was attached, 640 px
    /// at most), shown in its tile (slice 11.2); never the original.
    pub picture: Option<String>,
    /// The progress bar's name while uploading ("Uploading design.fig").
    pub progress_label: String,
    /// The tile's `x` ("Remove design.fig").
    pub remove_label: String,
    /// The tile as screen readers hear it ("design.fig, 1.2 of 4.8 MB").
    pub a11y_label: String,
}

/// What the status text says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatusKind {
    /// Slow mode counts down (`hourglass`).
    Slow,
    /// Not connected: what you send waits (`cloud-off`).
    Offline,
}

/// The status text beside the send button.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StatusLine {
    pub kind: StatusKind,
    /// As drawn: "12 s", "Will send when you're back online".
    pub text: String,
    /// As screen readers hear it (the field's description, and announced
    /// when it starts): "Slow mode is on. You can send again in 12 s."
    pub spoken: String,
    /// Slow mode's seconds left (0 offline): the host ticks while > 0.
    pub seconds: u64,
}

/// The composer of one channel.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ComposerModel {
    /// "Message #design": the placeholder and the field's name.
    pub placeholder: String,
    /// You may read the channel but not post: the strip's words, drawn
    /// instead of the frame.
    pub read_only: Option<String>,
    /// The reply or edit bar (`None` while writing, or when the message it
    /// would name is gone: see [`ComposerModel::mode_gone`]).
    pub context: Option<ContextBar>,
    /// The message the mode names isn't in the channel any more (deleted;
    /// or out of the window, unless a reply's author is known): the host
    /// goes back to writing.
    pub mode_gone: bool,
    /// The send button's name: "Send", or "Save" in edit mode.
    pub send_label: &'static str,
    /// The attachment tray, in the order attached.
    pub tiles: Vec<Tile>,
    /// Files in and none on its way: a message may go without words.
    pub has_files: bool,
    /// Nothing in the tray is on its way (a message waits for its files).
    pub settled: bool,
    /// The status text, if any (slow mode before offline).
    pub status: Option<StatusLine>,
    /// Your newest message in the window that you can edit: ↑ in an empty
    /// composer edits it.
    pub last_mine: Option<MessageId>,
    /// Your newest message isn't in the channel yet (still in the outbox):
    /// why ↑ can't edit it, said instead of editing an older one.
    pub last_waits: Option<&'static str>,
    /// In edit mode, the message has files: it may be saved without words.
    pub edit_has_files: bool,
    /// It writes a new forum post (a forum takes nothing else).
    pub new_post: bool,
}

impl ComposerModel {
    /// A message may go now, once there are words or files: you may post,
    /// slow mode isn't counting down and the tray is settled.
    #[must_use]
    pub fn may_send(&self) -> bool {
        self.read_only.is_none()
            && self.settled
            && !self
                .status
                .as_ref()
                .is_some_and(|s| s.kind == StatusKind::Slow)
    }

    /// Why what is written can't be scheduled (`empty`: no words), if it
    /// can't: a scheduled message is words alone, sent as a new message.
    #[must_use]
    pub fn cannot_schedule(&self, mode: Mode, empty: bool) -> Option<&'static str> {
        match mode {
            Mode::Edit(_) => Some(words::SCHEDULE_EDITING),
            Mode::Reply(_) => Some(words::SCHEDULE_REPLY),
            Mode::Write if self.new_post => Some(words::SCHEDULE_POST),
            Mode::Write if !self.tiles.is_empty() => Some(words::SCHEDULE_FILES),
            Mode::Write if empty => Some(words::SCHEDULE_EMPTY),
            Mode::Write => None,
        }
    }

    /// Slow mode's seconds left (0: not counting down).
    #[must_use]
    pub fn slow_seconds(&self) -> u64 {
        self.status
            .as_ref()
            .filter(|s| s.kind == StatusKind::Slow)
            .map_or(0, |s| s.seconds)
    }
}

impl ViewModel for ComposerModel {
    type Args = ComposerArgs;

    fn topics(engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        let mut topics = vec![
            Topic::Connection,
            Topic::People,
            Topic::Messages(args.channel),
            Topic::Uploads,
        ];
        topics.extend(args.edit_in.map(Topic::Messages));
        topics.extend(args.workspace.map(Topic::Channels));
        // The placeholder: a thread's, or a DM's people (S8, S9); a forum
        // post's thread, its forum's (S16).
        topics.push(Topic::Threads);
        if let Some(post) = engine.forums().post(args.channel) {
            topics.push(Topic::Forum(post.thread.channel));
        }
        if args.workspace.is_none() {
            topics.push(Topic::Dms);
        }
        topics
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        build::build(engine, args)
    }
}
