//! Workspace settings and Discover (S18; CLIENT-WORK V4.11; catalog slices 10.1–10.6, 4.6 and
//! 4.8; docs/04 §9.4 *Side navigation (settings)*, *Permission matrix*, *Table*, §9.8 *Stat
//! tile and chart*; the sample's admin pages, `admin.*` in docs/design/screen-inventory.md).
//!
//! - [`Page`] and [`GROUPS`]: the side navigation's pages, in the sample's order and groups.
//! - [`OverviewModel`] (`overview`): the workspace's numbers as stat tiles, members by role as
//!   a chart (with the same numbers as a table), its name, description, icon, default channel,
//!   a community's Discover listing, and its owner; what the person changed and hasn't saved
//!   is an [`overview_draft::OverviewDraft`].
//! - [`RolesModel`] (`roles`): the hierarchy, the selected role's editor and the permission
//!   matrix (Zanzibar-native: a role is a group, a checkbox is a grant; the owner is a person).
//! - [`ChannelAccessModel`] (`channel_access`): who can see, post in and manage a channel
//!   (roles or people, for good or for a while) and who is muted there.
//! - [`MembersModel`] (`members`): the members with their roles; changing roles, timing out,
//!   kicking and banning.
//! - [`InvitesModel`] (`invites`): the links that still work, revoked from here.
//! - [`ModerationModel`] (`moderation`): slow mode per channel, automod, the held messages'
//!   review queue, bans and timeouts.
//! - [`ScreeningModel`] (`screening`): rules screening and its rules channel.
//! - [`AuditModel`] (`audit`): the workspace's audit log, filtered, newest first, each entry
//!   opening to what it changed; [`audit_csv::audit_csv`] writes it as a CSV on the device.
//! - [`DiscoverPages`] and [`DiscoverModel`] (`discover`): public communities by category,
//!   language and words, and a preview before joining.
//!
//! Answers no store keeps (the numbers, the invites, Discover's pages and previews) are the
//! page's own state, handed in as arguments ([`Answer`]); the rest is read from the access
//! store, the audit log and the held messages, per topic.

pub mod audit;
pub mod audit_csv;
pub mod channel_access;
pub mod discover;
pub mod invites;
pub mod members;
pub mod moderation;
pub mod overview;
pub mod overview_draft;
mod page;
pub mod roles;
pub mod screening;
pub mod words;
mod words_overview;

#[cfg(test)]
mod tests;

use kizuna_client_core::backend::{Allowed, PersonId, WorkspaceId};
use kizuna_client_engine::Engine;

pub use crate::people::Answer;
pub use audit::{AuditArgs, AuditModel, AuditRow};
pub use channel_access::{AccessRow, ChannelAccessArgs, ChannelAccessModel};
pub use discover::{DiscoverArgs, DiscoverModel, DiscoverPages};
pub use invites::{InvitesArgs, InvitesModel};
pub use members::{MembersArgs, MembersModel};
pub use moderation::{ModerationArgs, ModerationModel};
pub use overview::{OverviewArgs, OverviewModel};
pub use page::{GROUPS, Page};
pub use roles::{RolesArgs, RolesModel};
pub use screening::{ScreeningArgs, ScreeningModel};

/// What a page shows while it isn't its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loading {
    /// The first answer is on its way.
    Loading,
    /// It failed: the words, and Try again.
    Failed,
    /// What came (maybe nothing).
    Ready,
}

/// Whether something may be done, and why not: the server's words for a control it disables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct May {
    pub yes: bool,
    /// While not: why (the contract's words), heard as the control's description.
    pub why: Option<&'static str>,
}

impl May {
    /// Allowed.
    #[must_use]
    pub const fn yes() -> Self {
        Self {
            yes: true,
            why: None,
        }
    }

    /// Not allowed, because `why`.
    #[must_use]
    pub const fn no(why: &'static str) -> Self {
        Self {
            yes: false,
            why: Some(why),
        }
    }

    /// What the access store says of `capability` in `workspace` (unknown yet: allowed, the
    /// server decides; its refusal shows).
    #[must_use]
    pub fn of(engine: &Engine, workspace: WorkspaceId, capability: &str) -> Self {
        let access = engine.access();
        if access.permissions(workspace).is_none() {
            return Self::yes();
        }
        match access.may(workspace, capability) {
            Allowed::Yes => Self::yes(),
            Allowed::No { because, .. } => Self::no(because.explain()),
        }
    }
}

/// `person`'s name as the people store has it ("Someone" until their profile comes).
#[must_use]
pub fn name_of(engine: &Engine, person: PersonId) -> String {
    engine.people().name(person)
}

/// Whether the person owns `workspace` (the access store's word once it is in, else the
/// workspace list's).
#[must_use]
pub fn owns(engine: &Engine, workspace: WorkspaceId) -> bool {
    match engine.access().permissions(workspace) {
        Some(p) => p.owner,
        None => engine
            .workspaces()
            .get(workspace)
            .is_some_and(|w| engine.me() == Some(w.owner_id)),
    }
}
