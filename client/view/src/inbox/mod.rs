//! The inbox (S10; docs/04 §9.11 "Inbox: mentions, replies, reactions"):
//! the filters with their unread counts, the notifications of the chosen
//! one as tall rows, newest first, and the list's state. Each row says who,
//! what, where (the sample's words) and how long ago, unread or not, with
//! the place opening it shows. Also here, for the host's other notification
//! parts: an OS notification's words for an alert ([`notice`]), the level
//! menus ([`levels`]), the email digest ([`digest`]) and the do not
//! disturb schedule's words ([`schedule`]).
//!
//! - **Topics:** [`Topic::Inbox`] (the rows, counts and state), and for the
//!   rows' words [`Topic::People`], [`Topic::Threads`], [`Topic::Dms`] and
//!   [`Topic::Channels`] of each workspace a row in the window is in (named
//!   again whenever the inbox moves).
//! - The window is the host's: rows outside it are never built.
//!
//! Not yet: the actors' faces (avatars come with the member list, S11).

pub mod arrival;
pub mod digest;
pub mod invites;
pub mod levels;
pub mod notice;
pub mod opening;
pub mod place;
mod rows;
pub mod schedule;
pub mod tag;
pub mod words;

use std::sync::Arc;

use kizuna_client_core::backend::NotificationKind;
use kizuna_client_engine::{Engine, Topic};

pub use opening::Destination;
pub use place::{Place, Target};
pub use rows::InboxRow;

use crate::channel::{Calendar, Minute};
use crate::{Rows, ViewModel, Window};

/// What the inbox is built for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxArgs {
    /// The rows in view.
    pub window: Window,
    /// The wall clock's minute, the host's: "4 min ago".
    pub now: Minute,
    pub calendar: Arc<Calendar>,
}

/// Where the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InboxState {
    /// Not asked for yet, or the first page is on its way: the skeleton.
    Loading,
    /// The first page failed: the screen error with Try again.
    Failed,
    /// Loaded: the rows (none: the filter's empty state).
    Ready,
}

/// One filter chip.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Filter {
    /// `None`: every kind.
    pub kind: Option<NotificationKind>,
    /// "Mentions (2)": what it says and what it is heard as.
    pub label: String,
    pub unread: u32,
    pub chosen: bool,
}

/// The inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxModel {
    pub state: InboxState,
    /// Why the first page failed (the screen error's sentence), or why the
    /// next did (said under the list).
    pub error: Option<String>,
    /// All, Mentions, Replies, Reactions.
    pub filters: [Filter; 4],
    /// The chosen filter's kind (`None`: all).
    pub chosen: Option<NotificationKind>,
    /// The chosen filter's unread notifications, and in words ("3 unread",
    /// "All caught up").
    pub unread: u32,
    pub unread_label: String,
    /// The list's name: "All, 4 unread".
    pub a11y_label: String,
    pub rows: Rows<InboxRow>,
    /// Older notifications follow the last row, and one is on its way.
    pub more: bool,
    pub loading_more: bool,
    /// As many as are held at once: older ones aren't shown.
    pub full: bool,
    /// The empty filter's headline and sentence.
    pub empty: (&'static str, &'static str),
}

/// The four filters' kinds, in order.
pub const KINDS: [Option<NotificationKind>; 4] = [
    None,
    Some(NotificationKind::Mention),
    Some(NotificationKind::Reply),
    Some(NotificationKind::Reaction),
];

/// A filter's name.
#[must_use]
pub const fn kind_label(kind: Option<NotificationKind>) -> &'static str {
    match kind {
        None => words::ALL,
        Some(NotificationKind::Mention) => words::MENTIONS,
        Some(NotificationKind::Reply) => words::REPLIES,
        Some(NotificationKind::Reaction) => words::REACTIONS,
    }
}

/// A filter's empty state.
#[must_use]
pub const fn empty(kind: Option<NotificationKind>) -> (&'static str, &'static str) {
    match kind {
        None => words::EMPTY_ALL,
        Some(NotificationKind::Mention) => words::EMPTY_MENTIONS,
        Some(NotificationKind::Reply) => words::EMPTY_REPLIES,
        Some(NotificationKind::Reaction) => words::EMPTY_REACTIONS,
    }
}

impl ViewModel for InboxModel {
    type Args = InboxArgs;

    fn topics(engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        let rows = engine.notifications().rows();
        let start = args.window.start().min(rows.len());
        let end = args.window.end().min(rows.len());
        let mut topics = vec![Topic::Inbox];
        topics.extend(place::topics(None));
        for n in rows.get(start..end).unwrap_or_default() {
            topics.extend(n.workspace.map(Topic::Channels));
        }
        topics
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.notifications();
        let chosen = store.tab();
        let counts = store.unread();
        let filters = KINDS.map(|kind| {
            let unread = counts.of(kind);
            Filter {
                kind,
                label: words::filter(kind_label(kind), unread),
                unread,
                chosen: kind == chosen,
            }
        });
        let state = match (store.loaded(), store.error(), store.fetching()) {
            (true, ..) => InboxState::Ready,
            (false, Some(_), false) => InboxState::Failed,
            (false, ..) => InboxState::Loading,
        };
        let all = store.rows();
        let rows = Rows::collect(args.window, all.len(), all.iter(), |_, n| {
            rows::row(engine, n, args)
        });
        let unread = counts.of(chosen);
        let next = store.loaded() && store.more();
        Self {
            state,
            error: store.error().map(str::to_owned),
            filters,
            chosen,
            unread,
            unread_label: words::unread(unread),
            a11y_label: words::list(kind_label(chosen), unread),
            rows,
            more: next,
            loading_more: next && store.fetching(),
            full: store.more() && store.full(),
            empty: empty(chosen),
        }
    }
}
