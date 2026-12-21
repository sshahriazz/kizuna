//! Workspaces, live (work-list S12; docs/04 §9.5, §9.9, CLIENT-WORK V4.5; catalog slices
//! 4.1–4.7). The logic is `kizuna_client_view::workspaces`' (plain Rust, tested without a
//! window); this crate draws it from the kit and drives it with the session.
//!
//! - [`NewWorkspaceScreen`]: the main pane's page for the rail's "Create a workspace" tile: the
//!   create form (a name, Team or Community) once the server's policy allows it (checking,
//!   only admins, or the check failed with Try again), then "Join with an invite" (a link or a
//!   code, with the invite's preview before joining, G79, when the host hands it S19's join
//!   screen: `NewWorkspaceScreen::with_join`). Enter submits each form; a rule broken shows
//!   beside its field; the new workspace opens once the server answers
//!   ([`NewWorkspaceEvent::Opened`]). The first run (S19)
//!   shows only its create form, inside its own page (`NewWorkspaceScreen::create_only`).
//! - [`SidebarHead`]: the sidebar's head, the open workspace's name, the whole of it the
//!   workspace menu's button (docs/04 §9.5). The menu: Invite people (disabled with why when
//!   your roles don't allow it), Create channel, Create category and Browse channels (the app
//!   answers [`HeadEvent`]: S14), Workspace settings ([`OpenWorkspaceSettings`], which the app
//!   opens: S18), Notification settings (coming soon, disabled with why), and Leave workspace
//!   (disabled for the owner, with the contract's words). It asks for your rights in the
//!   workspace once it opens.
//! - **Invite people** (`invite`): a dialog with the invite link in a copy field (reused if
//!   yours still works, else "Create link"), "Expires after" and "Max uses", "Revoke link"
//!   (asked first, in place), and a people search whose chosen people get personal invites
//!   ("Send invites"). Invites by email are coming soon (a disabled button with `mail`). The
//!   link's time left reads the host's [`Clock`] (G134).
//! - **Leave** (`leave`): the alert dialog "Leave Kizuna Core?" (§12.2), focus on Cancel; the
//!   danger button waits for the server, and the shell opens the first workspace left.
//!
//! Switching is the rail's (S2); Discover is S18's (`kizuna_feature_admin`).
//! What is left: F-S12 in docs/CLIENT-WORK.md.

mod clock;
mod head;
mod invite;
mod invite_people;
mod leave;
mod new_workspace;
mod words;

pub use clock::{Clock, set_clock};
pub use head::{HeadEvent, SidebarHead};
pub use new_workspace::{NewWorkspaceEvent, NewWorkspaceScreen};

gpui::actions!(
    workspaces,
    [
        /// Open the open workspace's settings (the workspace menu's "Workspace settings"):
        /// the app knows where they go (S18).
        OpenWorkspaceSettings
    ]
);

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// The "Create a workspace" page.
    pub const NEW_WORKSPACE_VIEW: &str = "new-workspace";
    /// The sidebar's head (the workspace menu's button).
    pub const HEAD_VIEW: &str = "sidebar-head";
    /// The invite dialog's content.
    pub const INVITE_VIEW: &str = "invite-people";
}
