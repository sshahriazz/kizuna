//! The list's spine: every loaded row in order as a borrowed source, with
//! the groups and the dividers worked out (docs/04 §6, §9.6). A walk over
//! the store's window and your messages on their way: no row is built
//! here, so walking all of them is cheap.

use std::collections::{HashMap, HashSet};

use kizuna_client_core::backend::{ChatMessage, MessageId, MessageKind, PersonId};
use kizuna_client_store::{LocalId, Outgoing, Page, Window as Loaded};

use super::dates::Calendar;
use super::{Edge, RowKey};

/// A run stays together while each message is within this of the one
/// before it (docs/04 §6: five minutes).
pub const GROUP_MS: u64 = 5 * 60 * 1_000;

/// One row of the list, as what it is made from.
#[derive(Debug, Clone, Copy)]
pub(super) enum Slot<'e> {
    Top(Edge),
    Day(i64),
    NewMessages,
    Message {
        m: &'e ChatMessage,
        key: RowKey,
        first: bool,
    },
    /// Yours on its way (or failed).
    Local {
        o: &'e Outgoing,
        first: bool,
    },
    /// Deleted while its row was in view, fading out: its last row stays
    /// for the build that saw it go.
    Leaving {
        m: &'e ChatMessage,
        key: RowKey,
    },
}

impl Slot<'_> {
    /// What the row is known by.
    pub fn key(&self) -> RowKey {
        match self {
            Self::Top(_) => RowKey::Top,
            Self::Day(day) => RowKey::Day(*day),
            Self::NewMessages => RowKey::NewMessages,
            Self::Message { key, .. } | Self::Leaving { key, .. } => *key,
            Self::Local { o, .. } => RowKey::Local(o.local_id),
        }
    }

    /// A message's row (not a divider or the top).
    pub fn is_message(&self) -> bool {
        matches!(
            self,
            Self::Message { .. } | Self::Local { .. } | Self::Leaving { .. }
        )
    }
}

/// What happened to a message deleted while the view lived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gone {
    /// The list fades it out (K7's `remove`): its row stays for this build.
    Leaving,
    /// No row: the list took it out, or it faded on an earlier build, or
    /// it was out of view.
    Vanished,
}

/// What a walk reads.
pub(super) struct Walk<'a, 'e> {
    pub window: &'e Loaded,
    /// Yours on their way to the channel, in the order written.
    pub outgoing: &'a [&'e Outgoing],
    /// The catalog's `new_messages_marker` for the channel.
    pub marker: Option<u64>,
    pub calendar: &'a Calendar,
    /// Yours sent while the view lived: their rows keep the local key.
    pub aliases: &'a HashMap<MessageId, LocalId>,
    pub gone: &'a HashMap<MessageId, Gone>,
}

/// The walk's answer.
#[derive(Debug, Default)]
pub(super) struct Spine<'e> {
    pub slots: Vec<Slot<'e>>,
    /// The first unread message is above the loaded ones: the "New
    /// messages" divider can't be placed (the top pill offers the jump).
    pub unread_above: bool,
}

/// Where a message stands for grouping.
#[derive(Debug, Clone, Copy)]
pub(super) struct Run {
    pub author: PersonId,
    /// Its day as the dividers place it.
    pub day: i64,
    pub at_ms: i64,
    /// A person's message that isn't a reply (system messages and replies
    /// stand alone).
    pub joins: bool,
}

/// The catalog's `message_groups`: a message starts a group unless the
/// one before it (with no divider between) has the same author, the same
/// day, is within [`GROUP_MS`], and neither is a system message or a
/// reply. A group's first row shows the avatar and the name line.
#[must_use]
pub(super) fn starts_group(before: Option<Run>, this: Run) -> bool {
    !before.is_some_and(|b| {
        b.joins
            && this.joins
            && b.author == this.author
            && b.day == this.day
            && this.at_ms.abs_diff(b.at_ms) <= GROUP_MS
    })
}

/// The row above the oldest loaded message, if any.
fn edge(window: &Loaded) -> Option<Edge> {
    if window.loading_older() {
        Some(Edge::Loading)
    } else if matches!(window.error(), Some((Page::Older, _))) {
        Some(Edge::Failed)
    } else if !window.more_before() {
        Some(Edge::Start)
    } else {
        None
    }
}

/// A person's message, not a reply: it may join a run.
fn joins(m: &ChatMessage) -> bool {
    m.reply_to.is_none()
        && matches!(
            m.kind,
            MessageKind::Text(_) | MessageKind::Deleted | MessageKind::Unreadable
        )
}

/// The walk's place: the day shown, the run so far, the divider due.
struct Place<'a, 'e> {
    slots: Vec<Slot<'e>>,
    calendar: &'a Calendar,
    day: Option<i64>,
    before: Option<Run>,
    marker: Option<u64>,
}

impl<'e> Place<'_, 'e> {
    /// The dividers due before a message at `at_ms` (`seq`: the server's;
    /// yours on their way have none), and its run.
    fn dividers(&mut self, at_ms: i64, seq: Option<u64>) -> i64 {
        let day = self.calendar.day(at_ms);
        // One divider per day: a message dated before the day shown (a
        // clock behind) stays under it.
        if self.day.is_none_or(|shown| day > shown) {
            self.slots.push(Slot::Day(day));
            self.day = Some(day);
            self.before = None;
        }
        // The catalog's `new_messages_marker`: above the first message
        // after where the channel was read up to when opened.
        if let (Some(after), Some(seq)) = (self.marker, seq)
            && seq > after
        {
            self.slots.push(Slot::NewMessages);
            self.marker = None;
            self.before = None;
        }
        self.day.unwrap_or(day)
    }

    /// Whether `run` starts a group; it is the run's last now.
    fn first(&mut self, run: Run) -> bool {
        let first = starts_group(self.before, run);
        self.before = Some(run);
        first
    }
}

/// Every row of the loaded run, in order: the top, then each day's
/// divider and messages with the "New messages" divider in its place,
/// then yours on their way when the window reaches the newest. Nothing
/// when the channel has no message (the model's empty note says so).
pub(super) fn walk<'e>(w: &Walk<'_, 'e>) -> Spine<'e> {
    if !w.window.is_loaded() {
        return Spine::default();
    }
    let messages = w.window.messages();
    let unread_above = w.marker.is_some_and(|marker| {
        w.window.more_before() && messages.first().is_some_and(|m| m.seq > marker)
    });
    let mut at = Place {
        slots: Vec::with_capacity(messages.len().saturating_add(w.outgoing.len()) + 8),
        calendar: w.calendar,
        day: None,
        before: None,
        marker: w.marker.filter(|_| !unread_above),
    };
    if let Some(edge) = edge(w.window) {
        at.slots.push(Slot::Top(edge));
    }
    let mut keys = HashSet::with_capacity(at.slots.capacity());
    for m in messages {
        let gone = w.gone.get(&m.id).copied();
        let key = w
            .aliases
            .get(&m.id)
            .map_or(RowKey::Message(m.id), |local| RowKey::Local(*local));
        // Each key once, whatever the store says (the list needs it so).
        if gone == Some(Gone::Vanished) || !keys.insert(key) {
            continue;
        }
        if gone == Some(Gone::Leaving) {
            // Its dividers stay above it while it fades; its run closes
            // over it at once.
            at.dividers(m.created_at_ms, Some(m.seq));
            at.slots.push(Slot::Leaving { m, key });
            continue;
        }
        let day = at.dividers(m.created_at_ms, Some(m.seq));
        let first = at.first(Run {
            author: m.author_id,
            day,
            at_ms: m.created_at_ms,
            joins: joins(m),
        });
        at.slots.push(Slot::Message { m, key, first });
    }
    if w.window.at_latest() {
        for o in w.outgoing {
            if !keys.insert(RowKey::Local(o.local_id)) {
                continue;
            }
            let day = at.dividers(o.written_at_ms, None);
            let first = at.first(Run {
                author: o.author,
                day,
                at_ms: o.written_at_ms,
                joins: o.options.reply_to.is_none(),
            });
            at.slots.push(Slot::Local { o, first });
        }
    }
    if !at.slots.iter().any(Slot::is_message) {
        at.slots.clear();
    }
    Spine {
        slots: at.slots,
        unread_above,
    }
}
