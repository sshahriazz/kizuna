//! Create a workspace, or join one with an invite (the rail's "Create a
//! workspace" tile, docs/04 §9.5; catalog slices 4.1 and 4.2): the main
//! pane's page with both, as v1's first run had them.
//!
//! - [`NewWorkspaceModel`] (topic [`Topic::Workspaces`]): whether this
//!   person may create a workspace on this server. The server's policy is
//!   unknown until it says (the store waits rather than assume): checking,
//!   allowed, only admins (the contract's words), or the check failed
//!   (Try again).
//! - [`CreateForm`] and [`JoinForm`]: the forms' own state, driven by the
//!   host with intents and replies. The name is checked here with the
//!   contract's rule and words; a link or code is read with the
//!   contract's parser (look-alike letters forgiven).
//!
//! Owner decisions: everyone may create workspaces (unless the server is
//! set to admins only); a Team is Slack-shaped (private, members make
//! channels), a Community Discord-shaped (it grows by links; admins make
//! the channels and categories).

use kizuna_client_core::backend::invites::{Parsed, parse};
use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, Reply, WorkspaceId, WorkspaceKind, workspace_name,
};
use kizuna_client_engine::{Engine, Intent, Outcome, Topic};

use super::failure::{Failure, sent};
use crate::ViewModel;

/// The section and the rail's tile (§9.5, the sample).
pub const CREATE_TITLE: &str = "Create a workspace";
/// Not in docs/04 yet (v1's first run).
pub const NAME: &str = "Workspace name";
pub const KIND: &str = "Kind";
pub const CREATE: &str = "Create workspace";
/// The join section (docs/design/screen-inventory.md: "Join with an
/// invite").
pub const JOIN_TITLE: &str = "Join with an invite";
/// Not in docs/04 yet (v1's first run).
pub const CODE: &str = "Invite link or code";
pub const JOIN: &str = "Join workspace";
/// Waiting for the server's policy. Not in docs/04 yet (v1's).
pub const CHECKING: &str = "Checking whether you can create workspaces here…";
/// The policy's fetch failed, then the server's words. Not in docs/04 yet.
pub const CHECK_FAILED: &str = "Couldn't check whether you can create workspaces";
/// Only admins may: the contract's words, and what to do instead.
pub const ADMINS_ONLY: &str =
    "Only admins can create workspaces on this server. Join one with an invite instead.";
/// What each kind is for, under its radio. Not in docs/04 yet (owner
/// decisions: Team = Slack-like, Community = Discord-like).
pub const TEAM_HINT: &str = "Private: people join by invite, and every member can make channels.";
pub const COMMUNITY_HINT: &str =
    "Grows by sharing links: admins make the channels and the categories.";

/// The kinds, in the order the radios show them.
pub const KINDS: [WorkspaceKind; 2] = [WorkspaceKind::Team, WorkspaceKind::Community];

/// What `kind` is for.
#[must_use]
pub const fn kind_hint(kind: WorkspaceKind) -> &'static str {
    match kind {
        WorkspaceKind::Team => TEAM_HINT,
        WorkspaceKind::Community => COMMUNITY_HINT,
    }
}

/// "Creating Tea Circle…", for screen readers. Not in docs/04 yet.
#[must_use]
pub fn creating(name: &str) -> String {
    format!("Creating {name}…")
}

/// "Joined Tea Circle.", for screen readers. Not in docs/04 yet.
#[must_use]
pub fn joined(name: &str) -> String {
    format!("Joined {name}.")
}

/// Whether this person may create a workspace here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateAccess {
    /// The form shows.
    Allowed,
    /// The server hasn't said yet ([`CHECKING`]).
    Checking,
    /// Only admins may ([`ADMINS_ONLY`]).
    Denied,
    /// The check failed: [`CHECK_FAILED`] and the server's words, with Try
    /// again.
    Unknown(String),
}

/// The page's state from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWorkspaceModel {
    pub access: CreateAccess,
    /// The policy is unknown and nobody is asking: the view asks
    /// (`Intent::RefreshWorkspaces`), once.
    pub ask_policy: bool,
}

impl ViewModel for NewWorkspaceModel {
    type Args = ();

    fn topics(_engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        vec![Topic::Workspaces]
    }

    fn build(engine: &Engine, _args: &Self::Args) -> Self {
        let store = engine.workspaces();
        let live = engine.is_live();
        let access = match (store.policy(), store.error()) {
            (Some(p), _) if p.may_create => CreateAccess::Allowed,
            (Some(_), _) => CreateAccess::Denied,
            // The simulation has no policy to fetch: its server decides.
            (None, _) if !live => CreateAccess::Allowed,
            (None, Some(why)) if !store.fetching() => {
                CreateAccess::Unknown(format!("{CHECK_FAILED}: {why}"))
            }
            (None, _) => CreateAccess::Checking,
        };
        Self {
            ask_policy: live
                && store.policy().is_none()
                && !store.fetching()
                && store.error().is_none(),
            access,
        }
    }
}

/// The create form: its kind, and the create on its way.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CreateForm {
    kind: WorkspaceKind,
    creating: Option<CommandId>,
    /// Beside the name (a rule broken) or under the button (anything else).
    pub error: Option<Failure>,
}

impl CreateForm {
    #[must_use]
    pub const fn kind(&self) -> WorkspaceKind {
        self.kind
    }

    /// Kind `index` of [`KINDS`] chosen.
    pub fn choose_kind(&mut self, index: usize) {
        if let Some(kind) = KINDS.get(index) {
            self.kind = *kind;
        }
    }

    /// The chosen kind's index in [`KINDS`].
    #[must_use]
    pub fn kind_index(&self) -> usize {
        KINDS.iter().position(|k| *k == self.kind).unwrap_or(0)
    }

    /// "Create workspace" with `raw` typed: the intent and the name, or
    /// the rule it breaks (beside the field). Nothing while one is on its
    /// way.
    pub fn create(&mut self, raw: &str) -> Option<(Intent, String)> {
        if self.creating.is_some() {
            return None;
        }
        match workspace_name(raw) {
            Ok(name) => {
                self.error = None;
                let intent = Intent::CreateWorkspace {
                    name: name.clone(),
                    kind: self.kind,
                };
                Some((intent, name))
            }
            Err(why) => {
                self.error = Some(Failure::invalid(why));
                None
            }
        }
    }

    /// The create went (or was refused).
    pub fn sent(&mut self, outcome: &Outcome) {
        match sent(outcome) {
            Ok(id) => self.creating = id,
            Err(failure) => self.error = Some(failure),
        }
    }

    #[must_use]
    pub const fn is_creating(&self) -> bool {
        self.creating.is_some()
    }

    /// Whether command `id` is the create on its way.
    #[must_use]
    pub fn waits_for(&self, id: CommandId) -> bool {
        self.creating == Some(id)
    }

    /// Command `id` answered: the new workspace (to open) and its name, or
    /// `None` (not this form's, or it failed and says so).
    pub fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<(WorkspaceId, String)> {
        if self.creating != Some(id) {
            return None;
        }
        self.creating = None;
        match result {
            Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(w))) => {
                Some((w.id, w.name.clone()))
            }
            Ok(_) => None,
            Err(error) => {
                self.error = Some(Failure::of(error));
                None
            }
        }
    }
}

/// The join form: the join on its way.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JoinForm {
    joining: Option<CommandId>,
    /// Beside the field (the link or code is wrong) or under the button.
    pub error: Option<Failure>,
}

impl JoinForm {
    /// `raw` typed so far: what is wrong with it whatever comes next (shown
    /// as the person types; an unfinished code is fine until Enter).
    #[must_use]
    pub fn check(raw: &str) -> Option<&'static str> {
        match parse(raw) {
            Parsed::Wrong(why) => Some(why),
            Parsed::Code(_) | Parsed::Incomplete(_) => None,
        }
    }

    /// "Join workspace" with `raw` typed: the intent, or what is missing
    /// (beside the field).
    pub fn join(&mut self, raw: &str) -> Option<Intent> {
        if self.joining.is_some() {
            return None;
        }
        match parse(raw) {
            Parsed::Code(code) => {
                self.error = None;
                Some(Intent::AcceptInvite { code })
            }
            Parsed::Incomplete(why) | Parsed::Wrong(why) => {
                self.error = Some(Failure::invalid(why));
                None
            }
        }
    }

    /// The join went (or was refused).
    pub fn sent(&mut self, outcome: &Outcome) {
        match sent(outcome) {
            Ok(id) => self.joining = id,
            Err(failure) => self.error = Some(failure),
        }
    }

    #[must_use]
    pub const fn is_joining(&self) -> bool {
        self.joining.is_some()
    }

    /// Whether command `id` is the join on its way.
    #[must_use]
    pub fn waits_for(&self, id: CommandId) -> bool {
        self.joining == Some(id)
    }

    /// Command `id` answered: the workspace joined (to open) and its name.
    pub fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<(WorkspaceId, String)> {
        if self.joining != Some(id) {
            return None;
        }
        self.joining = None;
        match result {
            Ok(Reply::Directory(DirectoryReply::Joined(w))) => Some((w.id, w.name.clone())),
            Ok(_) => None,
            Err(error) => {
                self.error = Some(Failure::of(error));
                None
            }
        }
    }
}
