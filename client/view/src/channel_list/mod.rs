//! A workspace's channels in the sidebar: the example list model (the
//! crate docs' rules, each followed here).
//!
//! - **Topics:** [`Topic::Channels`] of the workspace (the list, loading,
//!   failure), [`Topic::Subscriptions`] (which channel is open: the
//!   selected row) and [`Topic::Layout`] (the person's sections and
//!   collapsed categories, S14). Nothing else is read.
//! - **Rows** ([`groups`]): with personal sections (slice 5.5;
//!   docs/design/workspace-kinds.md §4), Starred and each section with its
//!   channels first, then a "Channels" header over the rest; then, as
//!   without sections, the uncategorised channels (no header without
//!   sections), then each category's header and its channels, indented
//!   (the store's order; empty categories too). A channel whose category
//!   isn't known here is uncategorised, as the store's `sections` has it.
//!   Channels the person hid are left out; a collapsed category shows its
//!   header only.
//! - **Window:** only the rows in [`ChannelListArgs::window`] are built;
//!   [`Rows::total`] counts them all.
//!
//! Not yet: unread and mention badges (readstate, C23; they will read each
//! visible channel's [`Topic::Head`]).

pub mod groups;
#[cfg(test)]
mod tests;

use kizuna_client_core::backend::{
    CategoryId, Channel, ChannelId, ChannelKind, SectionId, WorkspaceChannels, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};

use crate::{Glyph, Rows, Tone, ViewModel, Window};

/// The list's region, for screen readers (and the F6 cycle).
pub const REGION: &str = "Channels";
/// The first fetch is on its way.
pub const LOADING: &str = "Loading channels…";
/// The first fetch failed: nothing to show.
pub const LOAD_FAILED: &str = "Couldn't load channels";
/// A later fetch failed: the list shown is the one from before.
pub const REFRESH_FAILED: &str = "Couldn't refresh channels";
/// Loaded, and there is nothing in it.
pub const EMPTY: &str = "No channels yet";

/// Which workspace, and which rows are in view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelListArgs {
    pub workspace: WorkspaceId,
    pub window: Window,
}

/// Where the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListState {
    /// Never asked for: the view sends `Intent::FetchChannels` (opening a
    /// workspace does).
    NotAsked,
    /// The first fetch is on its way: nothing to show yet.
    Loading,
    /// The first fetch failed: nothing to show; Retry fetches again.
    Failed,
    /// The server has answered: the rows are its list (a later fetch may
    /// be on its way, or have failed: [`ChannelListModel::refreshing`],
    /// [`ChannelListModel::note`]).
    Ready,
}

/// A line above the rows: loading, a failure or an empty list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Note {
    pub text: String,
    /// The server's words on a failure, shown under the text.
    pub detail: Option<String>,
    pub tone: Tone,
    /// Offer Retry (it sends `Intent::FetchChannels`).
    pub retry: bool,
}

/// What a header heads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// A category of the workspace's (it collapses).
    Category(CategoryId),
    /// The person's Starred section.
    Starred,
    /// One of the person's own sections (renamed and removed from its
    /// menu).
    Section(SectionId),
    /// The channels in no section, when there are sections.
    Channels,
}

/// A category's or section's header.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CategoryRow {
    pub group: Group,
    /// Its name, as the server or the person has it.
    pub label: String,
    /// How many channels it holds (all of them, in view or not).
    pub channels: usize,
    /// The list's first row (no gap above it).
    pub first: bool,
    /// Collapsed: its channels aren't rows (a category's, synced).
    pub collapsed: bool,
    /// "Design, category, 3 channels", "Starred, section, 2 channels".
    pub a11y_label: String,
}

/// A channel.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChannelRow {
    /// What `Intent::OpenChannel` takes when it is clicked.
    pub id: ChannelId,
    /// Its name ("general"); the glyph stands in for the "#".
    pub label: String,
    pub glyph: Glyph,
    /// The channel open now.
    pub selected: bool,
    pub private: bool,
    /// The person may not post in it.
    pub read_only: bool,
    /// Inside a category.
    pub indented: bool,
    /// The first channel under its header (or of the uncategorised ones).
    pub first_in_group: bool,
    /// "general, private text channel, read only" (selection is the
    /// accessibility tree's own state, not said here).
    pub a11y_label: String,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ChannelListRow {
    Category(CategoryRow),
    Channel(ChannelRow),
}

/// A workspace's channels in the sidebar, for the rows in view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelListModel {
    pub workspace: WorkspaceId,
    pub state: ListState,
    /// A fetch is on its way while a list shows.
    pub refreshing: bool,
    /// Loading, a failure, or an empty list.
    pub note: Option<Note>,
    /// Offer "Create channel" (false until loaded).
    pub may_create_channels: bool,
    /// Offer "Create category" (false until loaded).
    pub may_create_categories: bool,
    /// The region's accessibility label ([`REGION`]).
    pub a11y_label: String,
    /// What the region holds, for screen readers: "12 channels in 3
    /// categories", or the note's text.
    pub a11y_summary: String,
    /// The rows in view.
    pub rows: Rows<ChannelListRow>,
}

impl ViewModel for ChannelListModel {
    type Args = ChannelListArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Channels(args.workspace),
            Topic::Subscriptions,
            Topic::Layout,
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.channels();
        let workspace = args.workspace;
        let list = store.get(workspace);
        let fetching = store.fetching(workspace);
        let error = store.error(workspace);
        let state = match (list, fetching, error) {
            (Some(_), _, _) => ListState::Ready,
            (None, true, _) => ListState::Loading,
            (None, false, Some(_)) => ListState::Failed,
            (None, false, None) => ListState::NotAsked,
        };
        let note = note_for(state, list, error);
        let open = engine.messages().open();
        let layout = engine.layout().layout();
        let rows = list.map_or_else(Rows::default, |list| {
            groups::rows_in(list, layout, args.window, open)
        });
        let a11y_summary = match (&note, list) {
            (None, Some(list)) => summary(list),
            (Some(note), _) => note.text.clone(),
            (None, None) => String::new(),
        };
        Self {
            workspace,
            state,
            refreshing: list.is_some() && fetching,
            note,
            may_create_channels: list.is_some_and(|l| l.may_create_channels),
            may_create_categories: list.is_some_and(|l| l.may_create_categories),
            a11y_label: REGION.to_owned(),
            a11y_summary,
            rows,
        }
    }
}

/// The line above the rows, if any.
fn note_for(
    state: ListState,
    list: Option<&WorkspaceChannels>,
    error: Option<&str>,
) -> Option<Note> {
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
    match (state, list) {
        (ListState::NotAsked, _) => None,
        (ListState::Loading, _) => Some(plain(LOADING)),
        (ListState::Failed, _) => Some(failed(LOAD_FAILED, Tone::Danger)),
        (ListState::Ready, _) if error.is_some() => Some(failed(REFRESH_FAILED, Tone::Warning)),
        (ListState::Ready, Some(list))
            if list.channels.is_empty() && list.categories.is_empty() =>
        {
            Some(plain(EMPTY))
        }
        (ListState::Ready, _) => None,
    }
}

/// What the channel's icon stands for.
pub(crate) fn glyph(channel: &Channel) -> Glyph {
    match channel.kind {
        ChannelKind::Text if channel.is_private => Glyph::PrivateChannel,
        ChannelKind::Text => Glyph::TextChannel,
        ChannelKind::Announcement => Glyph::AnnouncementChannel,
        ChannelKind::Forum => Glyph::ForumChannel,
    }
}

/// "general, private text channel, read only".
pub(crate) fn channel_a11y(channel: &Channel, read_only: bool) -> String {
    let kind = match channel.kind {
        ChannelKind::Text => "text channel",
        ChannelKind::Announcement => "announcement channel",
        ChannelKind::Forum => "forum channel",
    };
    let private = if channel.is_private { "private " } else { "" };
    let read_only = if read_only { ", read only" } else { "" };
    format!("{}, {private}{kind}{read_only}", channel.name)
}

/// "12 channels in 3 categories", "1 channel".
fn summary(list: &WorkspaceChannels) -> String {
    let channels = count(list.channels.len(), "channel", "channels");
    match list.categories.len() {
        0 => channels,
        n => format!("{channels} in {}", count(n, "category", "categories")),
    }
}

/// "1 channel", "3 channels".
pub(crate) fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
