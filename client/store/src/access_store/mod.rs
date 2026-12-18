//! Access (C20, slices 10.1 to 10.6), per workspace, as the server last
//! said it: its roles and grants (the role editor), what the person may
//! do there (effective permissions: the catalog's `allowed_actions` reads
//! them), its rules screening, automod rules and bans, the roles members
//! were given, and its channels' access lists and mutes.
//!
//! - **Fetched when asked for,** one command each ([`Fetch`]); every
//!   signed-in connection fetches again what was fetched
//!   ([`Access::reconnected`]): what came meanwhile was missed.
//! - **Answers and events** (`access.role_created` and the rest, `apply`)
//!   change what is loaded; nothing is guessed for what isn't.
//! - **`access.permissions_changed`** marks what the person may do there
//!   stale: fetched again (with the screening, if loaded) once no fetch of
//!   it is on its way ([`Access::take_stale`]). The app never works
//!   permissions out itself.
//! - Leaving a workspace forgets it; signing out or in forgets it all.

mod apply;
mod groups;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use kizuna_client_core::backend::{
    Allowed, AutomodRules, Bans, Because, ChannelAccess, ChannelId, CommandId,
    EffectivePermissions, HeldRole, PersonId, Role, RoleId, Roles, RulesScreening, WorkspaceId,
};

pub use groups::{MEMBERS, MemberListGroup, member_list_groups};

/// A fetch the store tracks: what it fetches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fetch {
    /// `access.fetch_roles`.
    Roles(WorkspaceId),
    /// `access.fetch_effective_permissions`.
    Permissions(WorkspaceId),
    /// `access.fetch_rules_screening`.
    Screening(WorkspaceId),
    /// `access.fetch_automod_rules`.
    Automod(WorkspaceId),
    /// `access.fetch_bans`, its first page…
    Bans(WorkspaceId),
    /// …or the next.
    MoreBans(WorkspaceId),
    /// `access.fetch_channel_access`.
    ChannelAccess {
        workspace: WorkspaceId,
        channel: ChannelId,
    },
}

impl Fetch {
    /// The workspace it is of.
    #[must_use]
    pub fn workspace(self) -> WorkspaceId {
        match self {
            Self::Roles(w)
            | Self::Permissions(w)
            | Self::Screening(w)
            | Self::Automod(w)
            | Self::Bans(w)
            | Self::MoreBans(w)
            | Self::ChannelAccess { workspace: w, .. } => w,
        }
    }
}

/// What is loaded of one workspace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Place {
    roles: Option<Roles>,
    permissions: Option<EffectivePermissions>,
    screening: Option<RulesScreening>,
    automod: Option<AutomodRules>,
    bans: Option<Bans>,
    /// The roles each member holds besides the base, as last given here or
    /// pushed.
    held: BTreeMap<PersonId, Vec<HeldRole>>,
}

/// The access store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Access {
    places: BTreeMap<WorkspaceId, Place>,
    /// Channels' lists, each with its workspace.
    lists: BTreeMap<ChannelId, ChannelAccess>,
    /// Fetches on their way.
    fetching: BTreeMap<CommandId, Fetch>,
    /// Why the last of each failed (what was loaded stays).
    errors: BTreeMap<Fetch, String>,
    /// What may have changed since loaded (the person's permissions, the
    /// screening): fetched again once none is on its way.
    stale: BTreeSet<Fetch>,
}

/// Not loaded, or not granted: no.
const NO: Allowed = Allowed::No {
    because: Because::NotGranted,
    until_ms: None,
};

impl Access {
    /// `workspace`'s roles, grants and the person's position, once loaded.
    #[must_use]
    pub fn roles(&self, workspace: WorkspaceId) -> Option<&Roles> {
        self.places.get(&workspace)?.roles.as_ref()
    }

    /// What the person may do in `workspace` and its channels, once loaded.
    #[must_use]
    pub fn permissions(&self, workspace: WorkspaceId) -> Option<&EffectivePermissions> {
        self.places.get(&workspace)?.permissions.as_ref()
    }

    /// Whether the person may `capability` in `workspace`, and why not
    /// (not loaded yet: no).
    #[must_use]
    pub fn may(&self, workspace: WorkspaceId, capability: &str) -> Allowed {
        self.permissions(workspace)
            .map_or(NO, |p| p.may(capability))
    }

    /// Whether the person may `permission` in `channel` of `workspace`,
    /// and why not (not loaded yet: no).
    #[must_use]
    pub fn may_in(&self, workspace: WorkspaceId, channel: ChannelId, permission: &str) -> Allowed {
        self.permissions(workspace)
            .map_or(NO, |p| p.may_in(channel, permission))
    }

    /// `workspace`'s rules screening as the person sees it, once loaded.
    #[must_use]
    pub fn screening(&self, workspace: WorkspaceId) -> Option<&RulesScreening> {
        self.places.get(&workspace)?.screening.as_ref()
    }

    /// `workspace`'s automod rules, once loaded.
    #[must_use]
    pub fn automod(&self, workspace: WorkspaceId) -> Option<&AutomodRules> {
        self.places.get(&workspace)?.automod.as_ref()
    }

    /// `workspace`'s bans loaded so far and its timeouts in force.
    #[must_use]
    pub fn bans(&self, workspace: WorkspaceId) -> Option<&Bans> {
        self.places.get(&workspace)?.bans.as_ref()
    }

    /// The roles `person` was last given in `workspace` (here or pushed);
    /// empty if none came.
    #[must_use]
    pub fn held(&self, workspace: WorkspaceId, person: PersonId) -> &[HeldRole] {
        self.places
            .get(&workspace)
            .and_then(|p| p.held.get(&person))
            .map_or(&[], Vec::as_slice)
    }

    /// The roles `person` was last given in `workspace`, if any came (here
    /// or pushed): unlike [`Self::held`], `None` tells "not heard" from
    /// "none" (S18's member list, which falls back to the page's).
    #[must_use]
    pub fn held_known(&self, workspace: WorkspaceId, person: PersonId) -> Option<&[HeldRole]> {
        self.places
            .get(&workspace)?
            .held
            .get(&person)
            .map(Vec::as_slice)
    }

    /// The most senior of `held` that isn't the base role, by `workspace`'s
    /// roles once loaded (the catalog's `member_top_role`).
    #[must_use]
    pub fn top_role(&self, workspace: WorkspaceId, held: &[RoleId]) -> Option<&Role> {
        let roles = self.roles(workspace)?;
        kizuna_client_core::backend::access::top_role(&roles.roles, held)
    }

    /// `channel`'s list and mutes, once loaded.
    #[must_use]
    pub fn channel_access(&self, channel: ChannelId) -> Option<&ChannelAccess> {
        self.lists.get(&channel)
    }

    /// Whether `fetch` is on its way.
    #[must_use]
    pub fn fetching(&self, fetch: Fetch) -> bool {
        self.fetching.values().any(|f| *f == fetch)
    }

    /// Why `fetch` last failed, if it did.
    #[must_use]
    pub fn error(&self, fetch: Fetch) -> Option<&str> {
        self.errors.get(&fetch).map(String::as_str)
    }

    /// `fetch` went as command `id`; true if loading starts to show.
    pub fn asked(&mut self, id: CommandId, fetch: Fetch) -> bool {
        let shows = !self.fetching(fetch);
        // Asked after the change: fresh.
        self.stale.remove(&fetch);
        self.fetching.insert(id, fetch);
        shows
    }

    /// The fetches to send again on a signed-in connection: everything
    /// loaded (events may have been missed meanwhile).
    #[must_use]
    pub fn reconnected(&self) -> Vec<Fetch> {
        let mut again = Vec::new();
        for (w, p) in &self.places {
            let loaded = [
                (p.roles.is_some(), Fetch::Roles(*w)),
                (p.permissions.is_some(), Fetch::Permissions(*w)),
                (p.screening.is_some(), Fetch::Screening(*w)),
                (p.automod.is_some(), Fetch::Automod(*w)),
                (p.bans.is_some(), Fetch::Bans(*w)),
            ];
            again.extend(loaded.into_iter().filter_map(|(yes, f)| yes.then_some(f)));
        }
        again.extend(self.lists.values().map(|l| Fetch::ChannelAccess {
            workspace: l.workspace,
            channel: l.channel,
        }));
        again
    }

    /// What `access.permissions_changed` left stale, to fetch again now:
    /// what the person may do there and the screening, those loaded, once
    /// no fetch of them is on its way.
    pub fn take_stale(&mut self) -> Vec<Fetch> {
        let ready: Vec<Fetch> = self
            .stale
            .iter()
            .copied()
            .filter(|f| !self.fetching(*f))
            .collect();
        for f in &ready {
            self.stale.remove(f);
        }
        ready
    }

    /// Forgets `workspace` (left, or gone), and its fetches on their way:
    /// true if anything was loaded.
    pub fn forget(&mut self, workspace: WorkspaceId) -> bool {
        let lists = self.lists.len();
        self.lists.retain(|_, l| l.workspace != workspace);
        self.fetching.retain(|_, f| f.workspace() != workspace);
        self.stale.retain(|f| f.workspace() != workspace);
        self.errors.retain(|f, _| f.workspace() != workspace);
        self.places.remove(&workspace).is_some() || self.lists.len() != lists
    }

    /// Forgets it all (signed out, or someone else signed in): the
    /// workspaces anything was loaded for.
    pub fn clear(&mut self) -> Vec<WorkspaceId> {
        let mut had: BTreeSet<WorkspaceId> = self.places.keys().copied().collect();
        had.extend(self.lists.values().map(|l| l.workspace));
        *self = Self::default();
        had.into_iter().collect()
    }
}
