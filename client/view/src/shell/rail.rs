//! The workspace rail (docs/04 §9.5 "Workspace rail", §11.3): the person's
//! workspaces in their order, the one open, and where each opens.
//!
//! - **Topics:** [`Topic::Workspaces`] (the list, loading, failure).
//!   Nothing else is read.
//! - **Window:** the rail draws every tile it has room for, so the model
//!   carries the first [`Window::MAX_ROWS`] (far more than any rail shows).
//!
//! Not yet: the unread pill and the mention badge (they add up the read
//! state of every channel in a workspace: the read-state screens), and a
//! workspace's picture (its icon, read like a file: C24).

use kizuna_client_core::backend::{ChannelId, Workspace, WorkspaceId, WorkspaceKind};
use kizuna_client_engine::{Engine, Topic};

use crate::{Rows, ViewModel, Window};

/// The rail's region, for screen readers (and the F6 cycle).
pub const REGION: &str = "Workspaces";
/// The first fetch is on its way.
pub const LOADING: &str = "Loading workspaces…";
/// The fetch failed and nothing is shown.
pub const LOAD_FAILED: &str = "Couldn't load workspaces";

/// Which workspace is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct RailArgs {
    pub open: Option<WorkspaceId>,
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

    fn topics(_engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        vec![Topic::Workspaces]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.workspaces();
        let list = store.list();
        let tile = |_: usize, w: &Workspace| RailWorkspace {
            id: w.id,
            name: w.name.clone(),
            kind: w.kind,
            selected: args.open == Some(w.id),
            default_channel: w.default_channel.as_ref().map(|c| c.id),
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
        }
    }
}
