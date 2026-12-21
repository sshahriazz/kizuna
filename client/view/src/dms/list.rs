//! The person's DMs and groups as rows: the sidebar's "Direct messages"
//! section and the DM list screen (docs/04 §9.5 "DM rows", §9.11).
//!
//! - **Topics:** [`Topic::Dms`] (the list, loading, failure, more),
//!   [`Topic::People`] and [`Topic::Connection`] (names, and who you are,
//!   as `Engine::me` says), [`Topic::Presence`] (the
//!   1:1 DMs' dots), [`Topic::ReadStates`] (unread and mentions),
//!   [`Topic::NotificationPrefs`] (muted) and [`Topic::Subscriptions`]
//!   (which is open: the selected row). Nothing else is read.
//! - **Muted:** a mute in force at [`DmListArgs::now`] covers the DM (its
//!   own, or every DM's); a timed one ends at
//!   [`DmListModel::mute_ends_ms`]: the view moves `now` on then.
//! - **Rows:** the store's order (newest activity first), or a search's
//!   results in the server's order ([`DmListArgs::found`]). A row names
//!   the DM, shows its faces (the person, or a group's first two), the
//!   person's presence, the newest message's preview, unread and the
//!   mention count (in a DM every message counts, docs/03).
//! - **Window:** only the rows in [`DmListArgs::window`] are built.

use kizuna_client_core::backend::{ChannelId, Dm, PersonId};
use kizuna_client_engine::{Engine, Topic};

use super::{
    DmFace, DmPresence, EMPTY, LOAD_FAILED, LOADING, NONE_FOUND, REFRESH_FAILED, REGION,
    UNREADABLE, YOU, face, mentions, title,
};
use crate::channel::Minute;
use crate::channel_list::{Note, mute_ends};
use crate::{Rows, Tone, ViewModel, Window};

/// The faces a group's row shows (docs/04 §9.5: "a stack of two faces").
pub const GROUP_FACES: usize = 2;

/// Which rows are in view, and a search's results to show instead of the
/// list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DmListArgs {
    pub window: Window,
    /// The DMs a search found (`ConversationIntent::SearchDms`'s answer),
    /// in its order; `None`: the list.
    pub found: Option<Vec<Dm>>,
    /// The minute the mutes are read at ([`DmListModel::mute_ends_ms`]).
    pub now: Minute,
}

/// Where the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DmListState {
    /// Never asked for: the view sends `ConversationIntent::FetchDms`.
    NotAsked,
    /// The first fetch is on its way, and nothing was kept to show.
    Loading,
    /// The first fetch failed, and nothing was kept: Retry fetches again.
    Failed,
    /// Rows to show (the server's list, what this device kept, or a
    /// search's results).
    Ready,
}

/// A DM or group.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DmRow {
    /// What opening it takes (`Intent::OpenChannel`).
    pub channel: ChannelId,
    /// The person, or the group's name ([`super::title`]).
    pub label: String,
    pub group: bool,
    /// The person, or a group's first [`GROUP_FACES`].
    pub faces: Vec<DmFace>,
    /// Everyone in it but you.
    pub people: usize,
    /// The person's, in a 1:1 DM.
    pub presence: Option<DmPresence>,
    /// The newest message ("You: See you there"); empty: none yet.
    pub preview: String,
    /// New messages not read yet.
    pub unread: bool,
    /// Mentions waiting (in a DM, its unread messages).
    pub mentions: u32,
    /// A mute in force covers it: `text-muted`, no unread weight.
    pub muted: bool,
    /// The one open now.
    pub selected: bool,
    /// The person is offline: the row is dimmed (the sample's).
    pub dimmed: bool,
    /// "Mei Chen, online, 2 mentions": the sidebar's row.
    pub a11y_label: String,
    /// The same with the preview: the DM list's line row.
    pub a11y_line: String,
}

/// The DMs, for the rows in view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmListModel {
    pub state: DmListState,
    /// A fetch is on its way while rows show.
    pub refreshing: bool,
    /// The list has more past its last row (`ConversationIntent::FetchMoreDms`).
    pub more: bool,
    /// Showing a search's results.
    pub searching: bool,
    /// Loading, a failure, or nothing to show.
    pub note: Option<Note>,
    /// The region's label ([`REGION`]).
    pub a11y_label: String,
    /// "4 direct messages", or the note's text.
    pub a11y_summary: String,
    pub rows: Rows<DmRow>,
    /// When the first timed mute in force ends (Unix ms): a row may stop
    /// being muted then, so the view moves [`DmListArgs::now`] on.
    pub mute_ends_ms: Option<i64>,
}

impl DmListModel {
    /// The row of `channel`, if it is in view.
    #[must_use]
    pub fn row(&self, channel: ChannelId) -> Option<&DmRow> {
        self.rows.as_slice().iter().find(|r| r.channel == channel)
    }
}

impl ViewModel for DmListModel {
    type Args = DmListArgs;

    fn topics(_engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Connection,
            Topic::Dms,
            Topic::NotificationPrefs,
            Topic::People,
            Topic::Presence,
            Topic::ReadStates,
            Topic::Subscriptions,
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.dms();
        let list: &[Dm] = args.found.as_deref().unwrap_or_else(|| store.list());
        let searching = args.found.is_some();
        let error = store.error().filter(|_| !searching);
        let state = match (searching || !list.is_empty(), store.fetching(), error) {
            (true, _, _) => DmListState::Ready,
            (false, _, _) if store.loaded() => DmListState::Ready,
            (false, true, _) => DmListState::Loading,
            (false, false, Some(_)) => DmListState::Failed,
            (false, false, None) => DmListState::NotAsked,
        };
        let note = note_for(state, list.is_empty(), searching, error);
        let open = engine.messages().open();
        let me = engine.me();
        let now_ms = args.now.unix_ms();
        let rows = Rows::collect(args.window, list.len(), list.iter(), |_, dm| {
            row(engine, dm, open, me, now_ms)
        });
        let a11y_summary = match &note {
            Some(note) => note.text.clone(),
            None => summary(list.len()),
        };
        Self {
            state,
            refreshing: !list.is_empty() && store.fetching() && !searching,
            more: !searching && store.next_page().is_some(),
            searching,
            note,
            a11y_label: REGION.to_owned(),
            a11y_summary,
            rows,
            mute_ends_ms: mute_ends(engine, now_ms),
        }
    }
}

/// The line above the rows, if any.
fn note_for(state: DmListState, empty: bool, searching: bool, error: Option<&str>) -> Option<Note> {
    let plain = |text: &str| Note {
        text: text.to_owned(),
        detail: None,
        tone: Tone::Neutral,
        retry: false,
    };
    let failed = |text: &str, tone| Note {
        text: text.to_owned(),
        detail: error.map(str::to_owned),
        tone,
        retry: true,
    };
    match state {
        DmListState::NotAsked => None,
        DmListState::Loading => Some(plain(LOADING)),
        DmListState::Failed => Some(failed(LOAD_FAILED, Tone::Danger)),
        DmListState::Ready if searching && empty => Some(plain(NONE_FOUND)),
        DmListState::Ready if error.is_some() => Some(failed(REFRESH_FAILED, Tone::Warning)),
        DmListState::Ready if empty => Some(plain(EMPTY)),
        DmListState::Ready => None,
    }
}

/// `dm`'s row.
fn row(
    engine: &Engine,
    dm: &Dm,
    open: Option<ChannelId>,
    me: Option<PersonId>,
    now_ms: i64,
) -> DmRow {
    let label = title(engine, dm);
    let presence = (!dm.group)
        .then(|| dm.participants.first())
        .flatten()
        .map(|p| DmPresence::of(engine, *p));
    let faces = dm
        .participants
        .iter()
        .take(if dm.group { GROUP_FACES } else { 1 })
        .map(|p| face(engine, *p))
        .collect();
    let reads = engine.read_states();
    let unread = reads.read_seq(dm.channel).is_some_and(|r| dm.last_seq > r);
    let mention_count = reads.channel_mention_count(dm.channel);
    let muted = engine
        .notifications()
        .channel_muted(dm.channel, None, now_ms);
    let preview = preview(engine, dm, me);
    let marks = Marks {
        unread,
        mentions: mention_count,
        muted,
    };
    let a11y_label = spoken(&label, presence, None, marks);
    let a11y_line = spoken(&label, presence, Some(&preview), marks);
    DmRow {
        channel: dm.channel,
        label,
        group: dm.group,
        faces,
        people: dm.participants.len(),
        presence,
        preview,
        unread,
        mentions: mention_count,
        muted,
        selected: open == Some(dm.channel),
        dimmed: presence == Some(DmPresence::Offline),
        a11y_label,
        a11y_line,
    }
}

/// The newest message's line: "You: …" for yours, "Mei Chen: …" in a
/// group, the words alone from the person in a 1:1 DM.
fn preview(engine: &Engine, dm: &Dm, me: Option<PersonId>) -> String {
    let Some(last) = &dm.last_message else {
        return String::new();
    };
    let words = if last.unreadable {
        UNREADABLE.to_owned()
    } else {
        // One line: the first of the message's.
        last.text
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    if Some(last.author) == me {
        format!("{YOU}: {words}")
    } else if dm.group {
        format!("{}: {words}", engine.people().name(last.author))
    } else {
        words
    }
}

/// A row's unread state, as [`spoken`] says it.
#[derive(Clone, Copy)]
struct Marks {
    unread: bool,
    mentions: u32,
    muted: bool,
}

/// What a screen reader hears: the name, the presence, the preview, then
/// unread (not when muted) or the mentions, then muted (the kit's order and
/// words, docs/04 §11.3).
fn spoken(
    label: &str,
    presence: Option<DmPresence>,
    preview: Option<&str>,
    marks: Marks,
) -> String {
    let mut name = label.to_owned();
    let mut add = |part: &str| {
        name.push_str(", ");
        name.push_str(part);
    };
    if let Some(presence) = presence {
        add(presence.spoken());
    }
    if let Some(preview) = preview.filter(|p| !p.is_empty()) {
        add(preview);
    }
    match marks.mentions {
        0 if marks.unread && !marks.muted => add("unread"),
        0 => {}
        n => add(&mentions(n)),
    }
    if marks.muted {
        add("muted");
    }
    name
}

/// "1 direct message", "4 direct messages". Not in docs/04 yet.
fn summary(n: usize) -> String {
    if n == 1 {
        "1 direct message".to_owned()
    } else {
        format!("{n} direct messages")
    }
}
