//! The workspace menu (docs/04 §9.5 "Sidebar header", §9.9 "Menu"): the
//! open workspace's name on the sidebar's head, the head as the menu's
//! button, and what each of the menu's items may do now.
//!
//! - **Topics:** [`Topic::Workspaces`] (the name, the kind, the owner),
//!   [`Topic::People`] and [`Topic::Connection`] (who you are:
//!   `Engine::me`), and [`Topic::Access`] of the open workspace (what you
//!   may do there: invite, and whether you own it).
//! - **Your rights** are fetched once a workspace opens: the model says so
//!   ([`WorkspaceMenuModel::ask_permissions`]) while they are neither known
//!   nor on their way, and the view asks. Until they are known, Invite
//!   people stays enabled (the server decides; its refusal shows in the
//!   dialog).
//! - **The owner can't leave** (they transfer ownership first): Leave
//!   workspace is disabled with the contract's words.
//! - **Create channel and Create category** (S14) follow the channel
//!   list's rights ([`Topic::Channels`] of the open workspace): disabled
//!   with the server's words without them, and until the list is in.

use kizuna_client_core::backend::directory::limits::OWNER_STAYS;
use kizuna_client_core::backend::{Allowed, WorkspaceId, WorkspaceKind};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::Fetch;

use crate::ViewModel;

/// The capability inviting needs (the contract's `manage_invites`).
pub const MANAGE_INVITES: &str = "manage_invites";

/// The menu's name for screen readers, before the workspace's ("Kizuna
/// Core: workspace menu").
pub const MENU: &str = "Workspace menu";
/// The menu's items, in order (§9.9 "Menus in v2: the workspace menu";
/// docs/design/screen-inventory.md: Invite people, Create channel,
/// Workspace settings, Leave workspace).
pub const INVITE: &str = "Invite people";
pub const CREATE_CHANNEL: &str = "Create channel";
pub const CREATE_CATEGORY: &str = "Create category";
pub const BROWSE: &str = "Browse channels";
pub const SETTINGS: &str = "Workspace settings";
pub const NOTIFICATIONS: &str = "Notification settings";
pub const LEAVE: &str = "Leave workspace";

/// Why the items whose screens aren't built yet are disabled.
/// Not in docs/04 yet.
pub const SETTINGS_SOON: &str = "Workspace settings are coming soon.";
/// Not in docs/04 yet.
pub const NOTIFICATIONS_SOON: &str = "Notification settings are coming soon.";

/// The leave confirmation's body (docs/04 §12.2's destructive question).
pub const LEAVE_BODY: &str = "You'll need a new invite to come back.";
/// Its safe choice.
pub const CANCEL: &str = "Cancel";

/// The leave confirmation's question: "Leave Kizuna Core?" (§12.2).
#[must_use]
pub fn leave_title(name: &str) -> String {
    format!("Leave {name}?")
}

/// The head's name, heard as a menu button: "Kizuna Core: workspace menu".
#[must_use]
pub fn menu_label(name: &str) -> String {
    format!("{name}: workspace menu")
}

/// Which workspace is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct WorkspaceMenuArgs {
    pub workspace: Option<WorkspaceId>,
}

/// Whether an item may be chosen now, and why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuAction {
    pub enabled: bool,
    /// While disabled: why, heard as the item's description.
    pub reason: Option<String>,
}

impl MenuAction {
    const fn allowed() -> Self {
        Self {
            enabled: true,
            reason: None,
        }
    }

    fn refused(why: &str) -> Self {
        Self {
            enabled: false,
            reason: Some(why.to_owned()),
        }
    }
}

/// The sidebar head and its menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMenuModel {
    /// The open workspace, once it is in the list.
    pub workspace: Option<WorkspaceId>,
    /// Its name ("" while none is open).
    pub name: String,
    pub kind: Option<WorkspaceKind>,
    /// The head's name as a menu button ([`menu_label`]).
    pub a11y_label: String,
    pub invite: MenuAction,
    pub create_channel: MenuAction,
    pub create_category: MenuAction,
    pub leave: MenuAction,
    /// You own it (so you can't leave it).
    pub owner: bool,
    /// Your rights here are neither known nor on their way: the view asks
    /// (`AccessIntent::FetchPermissions`).
    pub ask_permissions: bool,
    /// The leave confirmation's question ([`leave_title`]).
    pub leave_title: String,
}

impl WorkspaceMenuModel {
    /// A workspace is open: the head is a menu button.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.workspace.is_some()
    }
}

impl ViewModel for WorkspaceMenuModel {
    type Args = WorkspaceMenuArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        let mut topics = vec![Topic::Workspaces, Topic::People, Topic::Connection];
        topics.extend(args.workspace.map(Topic::Access));
        topics.extend(args.workspace.map(Topic::Channels));
        topics
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let workspace = args.workspace.and_then(|id| engine.workspaces().get(id));
        let Some(workspace) = workspace else {
            return Self {
                workspace: None,
                name: String::new(),
                kind: None,
                a11y_label: MENU.to_owned(),
                invite: MenuAction::allowed(),
                create_channel: MenuAction::allowed(),
                create_category: MenuAction::allowed(),
                leave: MenuAction::allowed(),
                owner: false,
                ask_permissions: false,
                leave_title: String::new(),
            };
        };
        let access = engine.access();
        let permissions = access.permissions(workspace.id);
        let owner =
            permissions.map_or_else(|| engine.me() == Some(workspace.owner_id), |p| p.owner);
        let invite = match permissions.map(|_| access.may(workspace.id, MANAGE_INVITES)) {
            Some(Allowed::No { because, .. }) => MenuAction::refused(because.explain()),
            Some(Allowed::Yes) | None => MenuAction::allowed(),
        };
        let leave = if owner {
            MenuAction::refused(OWNER_STAYS)
        } else {
            MenuAction::allowed()
        };
        let [channel, category] = crate::channels::create::may_create(
            engine.channels().get(workspace.id),
        )
        .map(|(may, why)| MenuAction {
            enabled: may,
            reason: why.map(str::to_owned),
        });
        Self {
            create_channel: channel,
            create_category: category,
            workspace: Some(workspace.id),
            name: workspace.name.clone(),
            kind: Some(workspace.kind),
            a11y_label: menu_label(&workspace.name),
            invite,
            leave,
            owner,
            ask_permissions: permissions.is_none()
                && !access.fetching(Fetch::Permissions(workspace.id)),
            leave_title: leave_title(&workspace.name),
        }
    }
}
