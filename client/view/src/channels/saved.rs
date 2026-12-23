//! The Saved screen (slice 7.5; the sidebar's Saved shortcut, docs/04
//! §9.5): three tabs, Saved (open items, newest saved first, with their
//! reminders), Completed (those marked done) and Scheduled (messages
//! waiting to be sent, soonest first, a failed one with why).
//!
//! - **Topics:** [`Topic::Saved`] and [`Topic::Scheduled`] (the lists),
//!   [`Topic::People`] and [`Topic::Dms`] (names), [`Topic::Workspaces`]
//!   and each loaded workspace's [`Topic::Channels`] (where each one is).
//! - **Window:** only the rows in view are built.
//!
//! The store keeps one saved list at a time, open or done: a tab whose
//! list isn't the one kept is loading (the host asks for it).

use std::sync::Arc;

use kizuna_client_core::backend::{
    ChannelId, MessageId, PersonId, SavedEntry, ScheduledId, ScheduledMessage, ScheduledStatus,
    WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};

use super::pins::said;
use super::words::{
    COMPLETED_EMPTY, NOT_OPENABLE, SAVED_EMPTY, SAVED_FAILED, SAVED_LOADING, SCHEDULED_EMPTY,
    SCHEDULED_FAILED,
};
use crate::channel::Calendar;
use crate::inbox::place::{Target, place};
use crate::people::times::when;
use crate::{Rows, ViewModel, Window};

/// The screen's tabs, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SavedTab {
    #[default]
    Saved,
    Completed,
    Scheduled,
}

impl SavedTab {
    pub const ALL: [Self; 3] = [Self::Saved, Self::Completed, Self::Scheduled];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Saved => super::words::TAB_SAVED,
            Self::Completed => super::words::TAB_COMPLETED,
            Self::Scheduled => super::words::TAB_SCHEDULED,
        }
    }
}

/// Which tab, which rows, and the clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedArgs {
    pub tab: SavedTab,
    pub calendar: Arc<Calendar>,
    pub now_ms: i64,
    pub window: Window,
}

/// What a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    /// A saved message (open or done).
    Saved {
        channel: ChannelId,
        message: MessageId,
        done: bool,
        remind_at_ms: Option<i64>,
    },
    /// A scheduled message.
    Scheduled { id: ScheduledId, channel: ChannelId },
}

/// One saved or scheduled message.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SavedRow {
    pub item: Item,
    /// "#design", "Mei Chen".
    pub place: String,
    /// Who wrote it (`None`: it can't be opened, or it is yours to send).
    pub author_id: Option<PersonId>,
    pub author: String,
    pub text: String,
    /// "Reminder tomorrow 09:00", "Sends Friday 09:00", "Saved 2 h ago".
    pub when: String,
    /// A failed send's why.
    pub problem: Option<String>,
    /// Where opening it goes; `None`: it can't be opened.
    pub target: Option<Target>,
    pub a11y_label: String,
}

/// The Saved screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedModel {
    pub tab: SavedTab,
    /// Loading, failed, nothing here.
    pub note: Option<&'static str>,
    /// The server's words when the fetch failed (Retry offered).
    pub failed: Option<String>,
    /// The tab's list isn't the one the store keeps, or isn't asked for:
    /// the host fetches it.
    pub wanted: bool,
    /// More saved items past these ("Show more").
    pub more: bool,
    pub rows: Rows<SavedRow>,
    /// "4 saved items".
    pub a11y_summary: String,
}

impl ViewModel for SavedModel {
    type Args = SavedArgs;

    fn topics(engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        let mut topics = vec![
            Topic::Saved,
            Topic::Scheduled,
            Topic::People,
            Topic::Dms,
            Topic::Workspaces,
        ];
        topics.extend(engine.channels().workspaces().map(Topic::Channels));
        topics
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        match args.tab {
            SavedTab::Saved | SavedTab::Completed => saved(engine, args),
            SavedTab::Scheduled => scheduled(engine, args),
        }
    }
}

/// `item` as the saved list has it now (a menu acts on what is there when an item is chosen,
/// not on what was there when it opened: another device may have changed it since, G148);
/// `None` if it is no longer listed. A scheduled message is acted on by its id as it is.
#[must_use]
pub fn current(engine: &Engine, item: Item) -> Option<Item> {
    let Item::Saved {
        channel, message, ..
    } = item
    else {
        return Some(item);
    };
    let store = engine.saved();
    store
        .entries()
        .iter()
        .map(|e| &e.item)
        .find(|i| i.channel == channel && i.message == message)
        .map(|i| Item::Saved {
            channel,
            message,
            done: i.done_at_ms.is_some(),
            remind_at_ms: i.remind_at_ms,
        })
}

/// The workspace `channel` is listed in, if any loaded list has it.
fn workspace_of(engine: &Engine, channel: ChannelId) -> Option<WorkspaceId> {
    let channels = engine.channels();
    channels.workspaces().find(|&w| {
        channels
            .get(w)
            .is_some_and(|l| l.channel(channel).is_some())
    })
}

fn saved(engine: &Engine, args: &SavedArgs) -> SavedModel {
    let store = engine.saved();
    let done = args.tab == SavedTab::Completed;
    let ours = store.loaded() && store.done() == done;
    let failed = store.error().map(str::to_owned).filter(|_| !ours);
    let entries: &[SavedEntry] = if ours { store.entries() } else { &[] };
    let rows = Rows::collect(args.window, entries.len(), entries.iter(), |_, e| {
        saved_row(engine, args, e)
    });
    let note = match (ours, &failed) {
        (false, Some(_)) => Some(SAVED_FAILED),
        (false, None) => Some(SAVED_LOADING),
        (true, _) if entries.is_empty() && done => Some(COMPLETED_EMPTY),
        (true, _) if entries.is_empty() => Some(SAVED_EMPTY),
        (true, _) => None,
    };
    SavedModel {
        tab: args.tab,
        note,
        wanted: !ours && !store.fetching() && failed.is_none(),
        failed,
        more: ours && store.next_page().is_some(),
        a11y_summary: note.map_or_else(
            || crate::channel_list::count(entries.len(), "saved item", "saved items"),
            str::to_owned,
        ),
        rows,
    }
}

fn saved_row(engine: &Engine, args: &SavedArgs, entry: &SavedEntry) -> SavedRow {
    let item = &entry.item;
    let at = place(engine, workspace_of(engine, item.channel), item.channel);
    let (author, text) = entry.message.as_ref().map_or_else(
        || (String::new(), NOT_OPENABLE.to_owned()),
        |m| said(engine, m),
    );
    let when = match (item.done_at_ms, item.remind_at_ms) {
        (None, Some(at)) if item.reminded_at_ms.is_none() => {
            format!("Reminder {}", when(&args.calendar, at, args.now_ms))
        }
        (None, Some(_)) => "Reminder went off".to_owned(),
        (Some(at), _) => format!("Completed {}", args.calendar.ago(at, args.now_ms).0),
        (None, None) => format!(
            "Saved {}",
            args.calendar.ago(item.saved_at_ms, args.now_ms).0
        ),
    };
    let a11y_label = format!("{author} {}: {text}, {when}", at.spoken)
        .trim_start()
        .to_owned();
    SavedRow {
        item: Item::Saved {
            channel: item.channel,
            message: item.message,
            done: item.done_at_ms.is_some(),
            remind_at_ms: item.remind_at_ms,
        },
        place: at.shown,
        author_id: entry.message.as_ref().map(|m| m.author_id),
        author,
        text,
        when,
        problem: None,
        target: entry.message.is_some().then_some(at.target),
        a11y_label,
    }
}

fn scheduled(engine: &Engine, args: &SavedArgs) -> SavedModel {
    let store = engine.scheduled();
    let ours = store.loaded();
    let failed = store.error().map(str::to_owned).filter(|_| !ours);
    let list: &[ScheduledMessage] = if ours { store.list() } else { &[] };
    let rows = Rows::collect(args.window, list.len(), list.iter(), |_, s| {
        scheduled_row(engine, args, s)
    });
    let note = match (ours, &failed) {
        (false, Some(_)) => Some(SCHEDULED_FAILED),
        (false, None) => Some(SAVED_LOADING),
        (true, _) if list.is_empty() => Some(SCHEDULED_EMPTY),
        (true, _) => None,
    };
    SavedModel {
        tab: args.tab,
        note,
        wanted: !ours && !store.fetching() && failed.is_none(),
        failed,
        more: false,
        a11y_summary: note.map_or_else(
            || crate::channel_list::count(list.len(), "scheduled message", "scheduled messages"),
            str::to_owned,
        ),
        rows,
    }
}

fn scheduled_row(engine: &Engine, args: &SavedArgs, s: &ScheduledMessage) -> SavedRow {
    let at = place(engine, workspace_of(engine, s.channel), s.channel);
    let text = s.text.clone().unwrap_or_else(|| NOT_OPENABLE.to_owned());
    let time = when(&args.calendar, s.send_at_ms, args.now_ms);
    let (when, problem) = match s.status {
        ScheduledStatus::Failed => (format!("Was due {time}"), Some(s.failure.clone())),
        ScheduledStatus::Sent => (format!("Sent {time}"), None),
        ScheduledStatus::Cancelled => ("Not sent".to_owned(), None),
        ScheduledStatus::Scheduled => (format!("Sends {time}"), None),
    };
    let mut a11y_label = format!("{}: {text}, {when}", at.spoken.trim_start_matches("in "));
    if let Some(why) = &problem {
        a11y_label.push_str(", couldn't send: ");
        a11y_label.push_str(why);
    }
    SavedRow {
        item: Item::Scheduled {
            id: s.id,
            channel: s.channel,
        },
        place: at.shown,
        author_id: None,
        author: String::new(),
        text,
        when,
        problem,
        target: Some(at.target),
        a11y_label,
    }
}
