//! Workspace settings and Discover, live (work-list S18; CLIENT-WORK V4.11; catalog slices
//! 10.1–10.6, 4.6 and 4.8; docs/04 §9.4 *Side navigation (settings)*, *Permission matrix*,
//! *Table*, §9.8 *Stat tile and chart*; the sample's `admin.*` screens), built from the admin
//! view models (`kizuna_client_view::admin`) and drawn from the kit.
//!
//! - [`AdminScreen`]: a workspace's settings in place of the sidebar and the main pane (the
//!   workspace menu's "Workspace settings"). The side navigation: Back (Esc) first, then the
//!   pages under their groups (↑ ↓ Home End between them, one Tab stop); each page its own view
//!   in the main pane's region, so F6 moves between them:
//!   - **Overview:** the numbers as stat tiles, members by role as a bar chart (heard as a
//!     table), the activity chart (coming soon: the server counts no days yet), the name,
//!     description and default channel (saved together), the owner; the icon colour and
//!     handing the workspace over coming soon.
//!   - **Roles:** the hierarchy (drag a role, or ⌥⇧↑ ⌥⇧↓, or Move up and Move down), the
//!     selected role's editor (name, who may mention it, shown apart, Delete after a question),
//!     New role, and the permission matrix; roles at or above yours locked, saying why. Each
//!     role's colour shows as a dot; choosing it is coming soon.
//!   - **Channel access:** a channel's list of roles and people with what each may do there
//!     (see, post, manage), for good or for a day or a week; add, change, remove; who is muted
//!     there, Mute someone and Unmute.
//!   - **Members:** found by name; a member's roles, time out (or end it), kick, ban.
//!   - **Invites:** the links that still work, in a data table; Revoke after a question.
//!   - **Moderation:** slow mode per channel; automod (links from new members, the word
//!     filter and its words); held messages (approve, reject); bans (Unban) and timeouts (End).
//!   - **Rules screening:** on or off, and the rules channel.
//!   - **Audit log:** filtered by actor and action, newest first, each entry opening to what
//!     changed; Load more; new entries arrive live. Export is coming soon.
//!   - **Retention, Legal holds, eDiscovery export, Integrations, Agents:** coming soon.
//! - [`DiscoverScreen`]: the main pane's page for the rail's "Discover communities": public
//!   communities by words, category and language, a page at a time; a card's preview (its
//!   channels, whether newcomers agree to rules), Join, or Open once joined.
//!
//! Not built here yet: F-S18 in docs/CLIENT-WORK.md.

mod clock;
mod discover;
mod discover_preview;
mod icon_picture;
mod nav;
mod pages;
mod screen;

use gpui::{App, actions};
use kizuna_ui_kit::Shortcut;

pub use clock::{Clock, set_clock};
pub use discover::{DiscoverEvent, DiscoverScreen};
pub use icon_picture::{IconSources, icon_source};
pub use kizuna_client_view::admin::Page;
pub use screen::{AdminEvent, AdminScreen, Regions};

actions!(
    admin,
    [
        /// The roles' hierarchy: move the focused role up one place.
        MoveRoleUp,
        /// The roles' hierarchy: move the focused role down one place.
        MoveRoleDown,
    ]
);

/// The roles' hierarchy's key context (its own ⌥⇧↑ ⌥⇧↓; the arrows are the kit's).
pub const ROLE_LIST: &str = "RoleList";

/// Workspace settings' shortcuts (v1's): move a role in the hierarchy.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const GROUP: &str = "Workspace settings";
    vec![
        Shortcut::new::<MoveRoleUp>(
            "admin.role-up",
            "Move a role up",
            GROUP,
            "alt-shift-up",
            Some(ROLE_LIST),
        ),
        Shortcut::new::<MoveRoleDown>(
            "admin.role-down",
            "Move a role down",
            GROUP,
            "alt-shift-down",
            Some(ROLE_LIST),
        ),
    ]
}

/// Registers Workspace settings' shortcuts with the app's and binds them. Call once at
/// startup, after the kit's `init`.
pub fn init(cx: &mut App) {
    kizuna_ui_kit::shortcuts::register(cx, shortcuts());
    kizuna_ui_kit::shortcuts::apply(cx);
}

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// The side navigation.
    pub const NAV_VIEW: &str = "admin-nav";
    pub const OVERVIEW_VIEW: &str = "admin-overview";
    pub const ROLES_VIEW: &str = "admin-roles";
    pub const CHANNEL_ACCESS_VIEW: &str = "admin-channel-access";
    pub const MEMBERS_VIEW: &str = "admin-members";
    pub const INVITES_VIEW: &str = "admin-invites";
    pub const MODERATION_VIEW: &str = "admin-moderation";
    pub const SCREENING_VIEW: &str = "admin-screening";
    pub const AUDIT_VIEW: &str = "admin-audit";
    /// The pages not built yet.
    pub const SOON_VIEW: &str = "admin-soon";
    /// Discover.
    pub const DISCOVER_VIEW: &str = "discover";
}
