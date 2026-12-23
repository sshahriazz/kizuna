//! The channel browser (slice 5.2; the main pane's "Browse channels"):
//! every channel the person may see in a workspace, searched by name, each
//! with what it is, how many are in it, and Join, Leave, Hide or Show.
//!
//! - **Topics:** [`Topic::Channels`] of the workspace (what you joined or
//!   hid since the search: the store's word wins over the search's) and
//!   [`Topic::Workspaces`] (its kind, its default channel).
//! - **Args:** the search's answer is reply-only (`Browsed`): the host
//!   keeps it ([`BrowseArgs::found`]) with the query it answered and the
//!   channels whose Join or Leave is on its way.
//! - **Window:** only the rows in view are built.

use kizuna_client_core::backend::{
    Channel, ChannelId, ChannelList, WorkspaceChannels, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};

use super::menu::{Choice, Membership, membership};
use super::words::{
    BROWSE_FAILED, BROWSE_LOADING, BROWSE_NO_MATCH, BROWSE_NONE, HIDE, JOIN, JOINED, LEAVE, SHOW,
    browse_rest, members,
};
use crate::channel_list::glyph;
use crate::{Glyph, Rows, ViewModel, Window};

/// Which workspace, what the server answered, what is on its way.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BrowseArgs {
    pub workspace: Option<WorkspaceId>,
    /// The query the answer is for.
    pub query: String,
    /// The server's answer; `None`: on its way.
    pub found: Option<Vec<Channel>>,
    /// The search failed: the server's words.
    pub failed: Option<String>,
    /// Channels whose Join, Leave, Hide or Show is on its way.
    pub busy: Vec<ChannelId>,
    pub window: Window,
}

/// What a row's button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowAction {
    Join,
    Leave,
    Hide,
    Show,
}

impl RowAction {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Join => JOIN,
            Self::Leave => LEAVE,
            Self::Hide => HIDE,
            Self::Show => SHOW,
        }
    }
}

/// A channel in the browser.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BrowseRow {
    pub id: ChannelId,
    pub name: String,
    pub glyph: Glyph,
    pub private: bool,
    pub topic: String,
    /// "12 members".
    pub members: String,
    /// "Joined", "Hidden" or nothing.
    pub status: Option<&'static str>,
    /// Pressing it opens the channel (it is in your sidebar's list).
    pub opens: bool,
    pub action: Option<RowAction>,
    pub action_choice: Choice,
    /// Its action is on its way.
    pub busy: bool,
    /// "design, private channel, 12 members, joined: what it's for".
    pub a11y_label: String,
}

/// Where the browser is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BrowseState {
    Loading,
    Failed(String),
    Ready,
}

/// The browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowseModel {
    pub workspace: Option<WorkspaceId>,
    pub state: BrowseState,
    /// Loading, a failure, no channels, no match.
    pub note: Option<&'static str>,
    pub rows: Rows<BrowseRow>,
    /// "12 channels".
    pub a11y_summary: String,
    /// Under the rows when more were found than are built: how to find the rest.
    pub rest: Option<String>,
}

impl ViewModel for BrowseModel {
    type Args = BrowseArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        let mut topics = vec![Topic::Workspaces];
        topics.extend(args.workspace.map(Topic::Channels));
        topics
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let state = match (&args.found, &args.failed) {
            (_, Some(why)) => BrowseState::Failed(why.clone()),
            (None, None) => BrowseState::Loading,
            (Some(_), None) => BrowseState::Ready,
        };
        let found = args.found.as_deref().unwrap_or_default();
        let list = args.workspace.and_then(|w| engine.channels().get(w));
        let default = args
            .workspace
            .and_then(|w| engine.workspaces().get(w))
            .and_then(|w| w.default_channel.as_ref())
            .map(|c| c.id);
        let rows = Rows::collect(args.window, found.len(), found.iter(), |_, c| {
            row(list, c, default, args.busy.contains(&c.id))
        });
        let note = match &state {
            BrowseState::Loading => Some(BROWSE_LOADING),
            BrowseState::Failed(_) => Some(BROWSE_FAILED),
            BrowseState::Ready if found.is_empty() && args.query.trim().is_empty() => {
                Some(BROWSE_NONE)
            }
            BrowseState::Ready if found.is_empty() => Some(BROWSE_NO_MATCH),
            BrowseState::Ready => None,
        };
        let a11y_summary = match note {
            Some(note) => note.to_owned(),
            None => crate::channel_list::count(found.len(), "channel", "channels"),
        };
        let rest = (state == BrowseState::Ready && rows.rows.len() < found.len())
            .then(|| browse_rest(rows.rows.len(), found.len()));
        Self {
            workspace: args.workspace,
            state,
            note,
            rows,
            a11y_summary,
            rest,
        }
    }
}

/// `found` as the browser shows it: the store's copy (joined, hidden) when
/// the sidebar's list has it.
fn row(
    list: Option<&WorkspaceChannels>,
    found: &Channel,
    default: Option<ChannelId>,
    busy: bool,
) -> BrowseRow {
    let kept = list.and_then(|l| l.channel(found.id));
    let team = list.is_some_and(|l| l.channel_list == ChannelList::Joined);
    let mut channel = kept.unwrap_or(found).clone();
    // A team's list holds exactly the channels you joined.
    if team {
        channel.joined = kept.is_some();
    }
    let ship = list.map(|l| membership(l, &channel, default));
    let (action, action_choice) = match ship {
        Some(m) if !m.joined && team => (Some(RowAction::Join), Choice::YES),
        Some(m) if m.hidden == Some(true) => (Some(RowAction::Show), Choice::YES),
        Some(m) if m.hidden == Some(false) => (Some(RowAction::Hide), m.hide),
        Some(Membership { leave: Some(c), .. }) => (Some(RowAction::Leave), c),
        _ => (None, Choice::YES),
    };
    let status = match ship {
        Some(m) if m.hidden == Some(true) => Some(super::words::HIDDEN),
        Some(m) if m.joined => Some(JOINED),
        _ => None,
    };
    let private = if channel.is_private {
        "private"
    } else {
        "public"
    };
    let mut a11y_label = format!(
        "{}, {private} channel, {}",
        channel.name,
        members(channel.member_count)
    );
    if let Some(status) = status {
        a11y_label.push_str(", ");
        a11y_label.push_str(&status.to_lowercase());
    }
    if !channel.topic.is_empty() {
        a11y_label.push_str(": ");
        a11y_label.push_str(&channel.topic);
    }
    BrowseRow {
        id: channel.id,
        name: channel.name.clone(),
        glyph: glyph(&channel),
        private: channel.is_private,
        topic: channel.topic.clone(),
        members: members(channel.member_count),
        status,
        opens: kept.is_some_and(|c| !c.hidden),
        action,
        action_choice,
        busy,
        a11y_label,
    }
}
