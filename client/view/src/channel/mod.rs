//! A channel's messages (docs/04 §9.6; work-list S3): the rows of the
//! message list as plain data, for the kit's virtual list (K7).
//!
//! - **Rows** ([`ChannelRow`]): the top (older loading, older failed, the
//!   start of the channel), day dividers, the "New messages" divider,
//!   messages (the first of a group or a continuation; tombstones; yours
//!   sending, queued offline, failed, held or rejected) and system
//!   messages. Each says what it shows (author, time, the body's render
//!   form, edited, reply quote, reactions, thread line, link cards) and
//!   what screen readers hear for it, and is known by its [`RowKey`] for
//!   as long as the view lives.
//! - **The spine**: every loaded row in order is walked cheaply as
//!   borrowed sources (the groups and dividers worked out there, `spine`),
//!   and each gets a signature: a hash of what it shows (`sig`). Rows are
//!   built only for the [`Window`] in view, and only when their signature
//!   moved: [`ChannelModel::keys`] has every loaded row's key, its
//!   [`Rows`] the window's rows.
//! - **Incremental**: [`ChannelView`] keeps the model with what it was
//!   built from and says how the rows changed ([`ListEdit`], what K7's
//!   `splice`, `push`, `remove` and `remeasure` take). [`ChannelModel`] is
//!   also a [`ViewModel`] built whole, for a [`crate::Memo`].
//! - **Topics**: the channel's [`Topic::Messages`] (its window and yours
//!   on their way), [`Topic::People`] (names and faces),
//!   [`Topic::ReadStates`] (the "New messages" divider),
//!   [`Topic::Connection`] (who you are, as sends are written),
//!   [`Topic::Saved`] (the saved mark), [`Topic::FileSaves`] (how each
//!   file's download stands), [`Topic::Downloads`] (a picture is read once
//!   its link is known) and, in a workspace, its [`Topic::Channels`] (channel names) and
//!   [`Topic::Access`] (roles, what you may do, the roles you hold).
//! - **Time**: no clock is read. The host hands in the minute it is now
//!   ([`Minute`]) and the person's [`Calendar`] (their time zone, from
//!   their profile or the device, and the words dates are written in).
//! - **Words**: `words`, one place each.
//!
//! - **Actions** (`actions`): what you may do with one message, worked
//!   out when asked ([`message_actions`]); **who reacted** (`reactors`):
//!   the sentence a reaction chip says. The saved mark is the saved
//!   store's ([`Topic::Saved`]).
//! - **Files** (`attachments`): each row's [`AttachmentView`]s.
//!
//! Not yet: names of people mentioned whom no message here was written by
//! (shown as "@Someone" until their profile is known).

pub mod actions;
pub mod attachments;
mod build;
mod context;
pub mod dates;
mod edits;
mod empty;
mod parts;
pub mod reactors;
mod rows;
mod sig;
mod spine;
mod typing;
mod view;
pub mod words;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use kizuna_client_core::backend::{ChannelId, ChatMessage, WorkspaceId};
use kizuna_client_engine::{Engine, Intent, Topic};
use kizuna_client_store::{Page, Window as Loaded};

pub use actions::{MessageActions, ThreadOffer, message_actions};
pub use attachments::{
    AttachmentKind, AttachmentPicture, AttachmentView, PictureFrom, PreviewView, SaveView, Stores,
};
pub use dates::{Calendar, Date, DateOrder, DateWords, HourCycle, Local, Minute, Zone};
pub use edits::ListEdit;
pub use empty::{EmptyWords, empty_words};
pub use rows::{
    AddReaction, ChannelRow, Content, DayRow, Edge, Edited, Face, MentionName, MessageRow,
    NewMessagesRow, Reaction, Reactions, ReplyQuote, RowKey, SendState, SystemEvent, SystemPart,
    SystemRow, ThreadLine, TimeLabel, TopRow,
};
pub use spine::GROUP_MS;
pub use typing::{TypingArgs, TypingModel, TypingPiece};
pub use view::{ChannelView, ListUpdate};

use crate::body::Body;
use crate::{Rows, Tone, ViewModel, Window};

/// Which channel, which rows are in view, and the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelArgs {
    pub channel: ChannelId,
    /// Its workspace (`None`: a DM or a group): its channels' names, its
    /// roles and what you may do there.
    pub workspace: Option<WorkspaceId>,
    pub window: Window,
    /// The wall clock's minute, the host's: "Today", "2 h ago".
    pub now: Minute,
    /// The person's time zone and the words dates are written in.
    pub calendar: Arc<Calendar>,
}

/// Where the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListState {
    /// Not opened: the view sends `Intent::OpenChannel` when it shows.
    NotOpen,
    /// The newest page is on its way: the skeleton (§9.8).
    Loading,
    /// The newest page failed: nothing to show; Try again
    /// ([`Retry::Latest`]).
    Failed,
    /// Loaded: the rows (none: the empty note).
    Ready,
}

/// Which page Try again asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Retry {
    Latest,
    Older,
    Newer,
}

impl Retry {
    /// The intent that asks for it again.
    #[must_use]
    pub fn intent(self, channel: ChannelId) -> Intent {
        match self {
            Self::Latest => Intent::JumpToPresent { channel },
            Self::Older => Intent::LoadOlder { channel },
            Self::Newer => Intent::LoadNewer { channel },
        }
    }
}

/// A line in the list's place or under it: loading, a failure, empty.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Note {
    pub text: String,
    /// The server's words on a failure, under the text.
    pub detail: Option<String>,
    pub tone: Tone,
    /// Offer Try again.
    pub retry: Option<Retry>,
}

/// Where the window is against the channel's newest (the jump pills,
/// §9.6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Present {
    /// The window reaches the newest message: what arrives is pushed at
    /// the bottom.
    pub at_latest: bool,
    /// Messages that came while the window was away from the newest.
    pub unseen: usize,
    /// The bottom pill's words, when it shows: "12 new messages", else
    /// "Jump to present". Away from the newest it sends
    /// `Intent::JumpToPresent`; at it, it scrolls down.
    pub jump: String,
    /// The first unread message is above the loaded ones: the top pill's
    /// words ("Jump to first unread").
    pub first_unread: Option<String>,
}

/// A channel's message list: its state, the keys of every loaded row and
/// the rows in the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelModel {
    pub channel: ChannelId,
    pub state: ListState,
    pub note: Option<Note>,
    pub present: Present,
    /// The list's region: "Messages in #general".
    pub a11y_label: String,
    /// What it says while it has no messages: a channel's words, or a DM's.
    pub empty: EmptyWords,
    /// Every loaded row's key, oldest first: the list's positions (its
    /// item count is their number), to find a message's place by.
    pub keys: Vec<RowKey>,
    /// The rows in the window (`total`: every loaded row).
    pub rows: Rows<ChannelRow>,
}

impl ChannelModel {
    /// Nothing built yet.
    fn empty(channel: ChannelId) -> Self {
        Self {
            channel,
            state: ListState::NotOpen,
            note: None,
            present: Present::default(),
            a11y_label: words::REGION.to_owned(),
            empty: EmptyWords::default(),
            keys: Vec::new(),
            rows: Rows::default(),
        }
    }

    /// Where the row known by `key` is among the loaded ones.
    #[must_use]
    pub fn position(&self, key: RowKey) -> Option<usize> {
        self.keys.iter().position(|k| *k == key)
    }
}

impl ViewModel for ChannelModel {
    type Args = ChannelArgs;

    fn topics(_engine: &Engine, args: &ChannelArgs) -> Vec<Topic> {
        topics(args)
    }

    fn build(engine: &Engine, args: &ChannelArgs) -> Self {
        ChannelView::new(engine, args.clone()).into_model()
    }
}

/// Message `m` drawn outside the list, read in `args`'s channel (its
/// window unused): a thread's root over its replies (9.3), the first of a
/// group, without its thread line. Reads the topics [`ChannelModel`] does
/// for `args`.
#[must_use]
pub fn lone_row(engine: &Engine, args: &ChannelArgs, m: &ChatMessage) -> ChannelRow {
    build::lone(m, &context::Context::read(engine, args))
}

/// `body`'s words on one line, as a quote shows them (mentions by name, a
/// spoiler hidden, at most [`words::EXCERPT_MAX`] characters), read in
/// `args`'s channel: a thread's root on its card (9.4).
#[must_use]
pub fn excerpt(engine: &Engine, args: &ChannelArgs, body: &Body) -> String {
    let cx = context::Context::read(engine, args);
    parts::line_of(body.form(), &cx, words::EXCERPT_MAX)
}

/// The topics a channel's model reads.
fn topics(args: &ChannelArgs) -> Vec<Topic> {
    let mut topics = vec![
        Topic::Messages(args.channel),
        Topic::People,
        Topic::ReadStates,
        Topic::Connection,
        Topic::Saved,
        Topic::FileSaves,
        Topic::Downloads,
    ];
    if let Some(ws) = args.workspace {
        topics.extend([Topic::Channels(ws), Topic::Access(ws)]);
    } else {
        // A DM's name, for its empty state.
        topics.push(Topic::Dms);
    }
    topics
}

/// The list's state, its note and where it is against the newest.
fn frame(
    window: Option<&Loaded>,
    empty: bool,
    unread_above: bool,
) -> (ListState, Option<Note>, Present) {
    let Some(w) = window else {
        return (ListState::NotOpen, None, Present::default());
    };
    let present = Present {
        at_latest: w.at_latest(),
        unseen: w.unseen(),
        jump: if w.unseen() > 0 {
            words::new_messages(w.unseen())
        } else {
            words::JUMP_TO_PRESENT.to_owned()
        },
        first_unread: unread_above.then(|| words::JUMP_TO_FIRST_UNREAD.to_owned()),
    };
    let note = |text: &str, detail: Option<&str>, tone, retry| Note {
        text: text.to_owned(),
        detail: detail.map(str::to_owned),
        tone,
        retry,
    };
    let failed = w.error();
    if !w.is_loaded() {
        return match failed {
            Some((_, why)) => (
                ListState::Failed,
                Some(note(
                    words::LOAD_FAILED,
                    Some(why),
                    Tone::Danger,
                    Some(Retry::Latest),
                )),
                present,
            ),
            None => (
                ListState::Loading,
                Some(note(words::LOADING, None, Tone::Neutral, None)),
                present,
            ),
        };
    }
    let note = match failed {
        // The top row says it, with its Try again; a jump that failed is
        // the screen's to say (S15), the rows staying as they were.
        Some((Page::Older | Page::Around(_) | Page::AroundSeq(_), _)) | None if !empty => None,
        Some((Page::Older | Page::Around(_) | Page::AroundSeq(_), _)) | None => {
            Some(note(words::EMPTY, None, Tone::Neutral, None))
        }
        Some((page, why)) => {
            let retry = if page == Page::Newer {
                Retry::Newer
            } else {
                Retry::Latest
            };
            Some(note(
                words::NEWER_FAILED,
                Some(why),
                Tone::Warning,
                Some(retry),
            ))
        }
    };
    (ListState::Ready, note, present)
}
