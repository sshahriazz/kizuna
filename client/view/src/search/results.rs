//! The search overlay's results as rows (docs/04 §9.9 "Search overlay",
//! catalog 12.2): grouped by channel under a heading row (where, and the
//! day of its first result), each result its author, time and excerpt with
//! the words that matched marked, and where opening it jumps (12.3).

use std::ops::Range;
use std::sync::Arc;

use kizuna_client_core::backend::{ChannelId, ChannelKind, MessageId, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};

use super::query::Hit;
use super::words;
use crate::ViewModel;
use crate::channel::{Calendar, Face, Minute};

/// Where opening a result goes: its message, in its channel (and thread).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Jump {
    /// The channel's workspace (`None`: a DM or group, or a channel whose
    /// list isn't loaded).
    pub workspace: Option<WorkspaceId>,
    /// The channel it is in (a thread's parent).
    pub channel: ChannelId,
    /// The thread it is a reply in.
    pub thread: Option<ChannelId>,
    pub message: MessageId,
}

/// What leads a heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    /// A channel: its kind glyph.
    Channel { forum: bool, private: bool },
    /// A DM or group.
    Dm,
}

/// A channel's heading over its results.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResultHeading {
    pub channel: ChannelId,
    pub place: Place,
    /// "design" (the glyph says it is a channel), "Mei Chen".
    pub label: String,
    /// The day of its first result ("Today", "Tuesday", "3 December").
    pub date: String,
    /// How many of its results show.
    pub count: usize,
    /// "#design, 3 results, Today".
    pub a11y_label: String,
}

/// A result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultRow {
    pub open: Jump,
    pub author: Face,
    /// "14:05", "Yesterday 17:42".
    pub time: String,
    /// The excerpt, on one line (the kit clamps it to two).
    pub snippet: String,
    /// The words that matched: byte ranges of `snippet`, in order, apart.
    pub marks: Vec<Range<usize>>,
    /// "Mei Chen, 14:05: …the rail spacing feels tight…".
    pub a11y_label: String,
}

/// A row of the results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchRow {
    Heading(ResultHeading),
    Result(ResultRow),
}

/// The results, and the time they are written for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchArgs {
    pub hits: Vec<Hit>,
    /// The wall clock's minute, the host's.
    pub now: Minute,
    pub calendar: Arc<Calendar>,
}

/// The results as rows, headings among them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchModel {
    pub rows: Vec<SearchRow>,
}

impl SearchModel {
    /// The results alone, in order (the keyboard's place counts them).
    pub fn results(&self) -> impl Iterator<Item = &ResultRow> {
        self.rows.iter().filter_map(|r| match r {
            SearchRow::Result(r) => Some(r),
            SearchRow::Heading(_) => None,
        })
    }

    /// Result `index` in [`SearchModel::results`]' order.
    #[must_use]
    pub fn result(&self, index: usize) -> Option<&ResultRow> {
        self.results().nth(index)
    }
}

impl ViewModel for SearchModel {
    type Args = SearchArgs;

    fn topics(engine: &Engine, _: &SearchArgs) -> Vec<Topic> {
        // Authors' names and faces; the channels' names (every workspace's
        // lists) and the DMs' names.
        let mut topics = vec![Topic::People, Topic::Workspaces, Topic::Dms];
        topics.extend(
            engine
                .workspaces()
                .list()
                .iter()
                .map(|w| Topic::Channels(w.id)),
        );
        topics
    }

    fn build(engine: &Engine, args: &SearchArgs) -> Self {
        let today = args.calendar.day(args.now.unix_ms());
        // Each channel's results under one heading, the channels in the
        // order their first result came (best first), across pages.
        let mut groups: Vec<(ChannelId, Vec<&Hit>)> = Vec::new();
        for hit in &args.hits {
            match groups.iter_mut().find(|(c, _)| *c == hit.channel) {
                Some((_, hits)) => hits.push(hit),
                None => groups.push((hit.channel, vec![hit])),
            }
        }
        let mut rows = Vec::with_capacity(args.hits.len() + groups.len());
        for (channel, hits) in groups {
            let (workspace, place, label) = where_is(engine, channel);
            let first = hits.first().map_or(0, |h| h.at_ms);
            let date = args
                .calendar
                .words
                .day_label(args.calendar.day(first), today);
            let count = hits.len();
            let results = words::count(count);
            let said = match place {
                Place::Channel { .. } => format!("#{label}, {results}, {date}"),
                Place::Dm => format!("{label}, {results}, {date}"),
            };
            rows.push(SearchRow::Heading(ResultHeading {
                channel,
                place,
                label,
                date,
                count,
                a11y_label: said,
            }));
            for hit in hits {
                let author = Face::of(engine.people(), engine.me(), hit.author);
                let time = args.calendar.time(hit.at_ms, today).label;
                let a11y_label = format!("{}, {time}: {}", author.name, hit.snippet);
                rows.push(SearchRow::Result(ResultRow {
                    open: Jump {
                        workspace,
                        channel: hit.channel,
                        thread: hit.thread,
                        message: hit.message,
                    },
                    author,
                    time,
                    snippet: hit.snippet.clone(),
                    marks: byte_ranges(&hit.snippet, &hit.highlights),
                    a11y_label,
                }));
            }
        }
        Self { rows }
    }
}

/// Where `channel` is: its workspace, what it is and its name, from the
/// loaded lists and the DMs.
fn where_is(engine: &Engine, channel: ChannelId) -> (Option<WorkspaceId>, Place, String) {
    for w in engine.workspaces().list() {
        if let Some(c) = engine.channels().get(w.id).and_then(|l| l.channel(channel)) {
            let place = Place::Channel {
                forum: c.kind == ChannelKind::Forum,
                private: c.is_private,
            };
            return (Some(w.id), place, c.name.clone());
        }
    }
    match engine.dms().get(channel) {
        Some(dm) => (None, Place::Dm, crate::dms::title(engine, dm)),
        None => (
            None,
            Place::Channel {
                forum: false,
                private: false,
            },
            words::SOME_CHANNEL.to_owned(),
        ),
    }
}

/// `highlights` (`[start, end)` in characters) as byte ranges of `text`:
/// in order, apart, inside it; empty and backwards ones dropped.
#[must_use]
pub fn byte_ranges(text: &str, highlights: &[(u32, u32)]) -> Vec<Range<usize>> {
    let bounds: Vec<usize> = text
        .char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(text.len()))
        .collect();
    let byte = |char_at: u32| {
        usize::try_from(char_at)
            .ok()
            .and_then(|i| bounds.get(i).copied())
            .unwrap_or(text.len())
    };
    let mut ranges: Vec<Range<usize>> = highlights
        .iter()
        .map(|&(start, end)| byte(start)..byte(end))
        .filter(|r| r.start < r.end)
        .collect();
    ranges.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for r in ranges {
        match out.last_mut() {
            Some(prev) if r.start <= prev.end => prev.end = prev.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}
