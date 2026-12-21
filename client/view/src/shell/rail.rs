//! The workspace rail (docs/04 §9.5 "Workspace rail", §11.3): the person's
//! workspaces in their order, the one open, and where each opens.
//!
//! - **Topics:** [`Topic::Workspaces`] (the list, loading, failure), and
//!   for each tile's marks (§9.5: the unread pill, the mention badge)
//!   [`Topic::ReadStates`], [`Topic::NotificationPrefs`] (a muted channel
//!   doesn't make its workspace unread), each workspace's
//!   [`Topic::Channels`] ([`Topic::Threads`] until they are known) and the
//!   [`Topic::Head`] of each channel read there.
//! - **Time:** a timed mute ends at a minute: the model is built for
//!   [`RailArgs::now`] and says when the first mute in force ends
//!   ([`RailModel::mute_ends_ms`]), so the view builds it again then.
//! - **Window:** the rail draws every tile it has room for, so the model
//!   carries the first [`Window::MAX_ROWS`] (far more than any rail shows).
//!
//! A workspace's picture (its icon) is read like a file: the model carries
//! its id ([`RailWorkspace::icon`]).

use kizuna_client_core::backend::{AttachmentId, ChannelId, Workspace, WorkspaceId, WorkspaceKind};
use kizuna_client_engine::{Engine, Topic};

use crate::channel::Minute;
use crate::{Rows, ViewModel, Window};

/// The rail's region, for screen readers (and the F6 cycle).
pub const REGION: &str = "Workspaces";
/// The first fetch is on its way.
pub const LOADING: &str = "Loading workspaces…";
/// The open workspace's tile in a compact window, as heard: what pressing it does.
pub const SHOWS_SIDEBAR: &str = "Shows the sidebar";
/// The same while the sidebar shows.
pub const HIDES_SIDEBAR: &str = "Hides the sidebar";
/// The fetch failed and nothing is shown.
pub const LOAD_FAILED: &str = "Couldn't load workspaces";

/// Which workspace is open, and when (a timed mute ends at a minute).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct RailArgs {
    pub open: Option<WorkspaceId>,
    pub now: Minute,
}

/// A workspace's tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailWorkspace {
    /// What opening it takes.
    pub id: WorkspaceId,
    /// Its name ("Kizuna Core"); the kit draws its initials from it.
    pub name: String,
    pub kind: WorkspaceKind,
    /// The open one.
    pub selected: bool,
    /// Where it opens (#general when it was made).
    pub default_channel: Option<ChannelId>,
    /// Its icon colour (`0..ICON_COLOURS`), chosen in its settings; `None`: none chosen. Not
    /// drawn yet: the tile takes its ID's hue until G39 maps the chosen colours (owner
    /// decision 15).
    pub colour: Option<u32>,
    /// Its uploaded icon, read like a file; `None`: its initials on its colour.
    pub icon: Option<AttachmentId>,
    /// One of its channels has something unread and isn't muted: the unread pill (its threads
    /// don't count).
    pub unread: bool,
    /// The mentions waiting in its channels and their threads: the badge.
    pub mentions: u32,
}

/// The rail's workspaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailModel {
    /// The tiles, in the person's order.
    pub workspaces: Rows<RailWorkspace>,
    /// Nothing is loaded yet and a fetch is on its way.
    pub loading: bool,
    /// Nothing is loaded and the fetch failed: [`LOAD_FAILED`], with the
    /// server's words.
    pub failed: Option<String>,
    /// The region's label ([`REGION`]).
    pub a11y_label: String,
    /// When the first timed mute in force ends (Unix ms): build again then.
    pub mute_ends_ms: Option<i64>,
}

impl RailModel {
    /// The open workspace's tile, if it is on the rail.
    #[must_use]
    pub fn selected(&self) -> Option<&RailWorkspace> {
        self.workspaces.as_slice().iter().find(|w| w.selected)
    }

    /// The first workspace: where the window opens when none is chosen.
    #[must_use]
    pub fn first(&self) -> Option<&RailWorkspace> {
        self.workspaces.as_slice().first()
    }

    /// Workspace `id`'s tile, if it is on the rail.
    #[must_use]
    pub fn get(&self, id: WorkspaceId) -> Option<&RailWorkspace> {
        self.workspaces.as_slice().iter().find(|w| w.id == id)
    }
}

impl ViewModel for RailModel {
    type Args = RailArgs;

    fn topics(engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        let mut topics = vec![
            Topic::Workspaces,
            Topic::ReadStates,
            Topic::NotificationPrefs,
            // A workspace whose channels aren't known yet counts what isn't a thread.
            Topic::Threads,
        ];
        let listed = engine.workspaces().list();
        let shown = listed.iter().take(Window::MAX_ROWS);
        topics.extend(shown.map(|w| Topic::Channels(w.id)));
        let on_rail = |w: Option<WorkspaceId>| w.is_some_and(|w| listed.iter().any(|l| l.id == w));
        topics.extend(
            engine
                .read_states()
                .all()
                .filter(|s| on_rail(s.workspace))
                .map(|s| Topic::Head(s.channel)),
        );
        topics
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.workspaces();
        let list = store.list();
        let now_ms = args.now.unix_ms();
        let tile = |_: usize, w: &Workspace| RailWorkspace {
            unread: engine.workspace_unread(w.id, now_ms),
            mentions: engine.read_states().workspace_mention_count(w.id),
            id: w.id,
            name: w.name.clone(),
            kind: w.kind,
            selected: args.open == Some(w.id),
            default_channel: w.default_channel.as_ref().map(|c| c.id),
            colour: w.about.icon_colour,
            icon: w.about.icon,
        };
        let empty = list.is_empty() && !store.loaded();
        Self {
            workspaces: Rows::collect(Window::top(Window::MAX_ROWS), list.len(), list.iter(), tile),
            loading: empty && store.fetching(),
            failed: store
                .error()
                .filter(|_| empty)
                .map(|why| format!("{LOAD_FAILED}: {why}")),
            a11y_label: REGION.to_owned(),
            mute_ends_ms: crate::channel_list::mute_ends(engine, now_ms),
        }
    }
}
