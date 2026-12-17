//! The person's workspaces on a live server (slices 4.1, 4.4 to 4.6): one
//! list the whole app reads, in rail order, as the server last said,
//! never guessed.
//!
//! - Fetched (`directory.fetch_my_workspaces`) every time a signed-in
//!   connection opens, so it is fresh after a reconnect or a sign-in.
//! - A workspace made or joined here (the create, accept or join reply) or
//!   on another device (the `directory.workspace_created` and
//!   `directory.member_joined` pushes) joins it at once; each appears once,
//!   however it arrives. One left here (the leave reply) or anywhere (the
//!   `directory.member_left` push: left, kicked or banned) goes at once,
//!   and the engine forgets its channels ([`Workspaces::take_gone`]).
//! - A change to one (the update or transfer reply, the
//!   `directory.workspace_updated` push) replaces it, keeping when the
//!   person joined (the push doesn't say).
//! - The rail's order shows at once when the person moves a workspace
//!   ([`Workspaces::reorder`]); the answer, or the
//!   `directory.workspaces_reordered` push, is the order then. Only the
//!   latest move's answer counts; if it fails, the list is fetched again
//!   ([`Workspaces::take_stale`]).
//! - The policy (may this person create one?) is `None` until the server
//!   has said: screens wait for it rather than assume either answer. The
//!   server checks again on every create anyway.
//! - Signing out or in forgets it all.

use std::collections::BTreeSet;

use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, Push, Reply, Workspace, WorkspaceId, WorkspacePolicy,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Workspaces {
    list: Vec<Workspace>,
    policy: Option<WorkspacePolicy>,
    /// The fetch on its way, if any.
    fetching: Option<CommandId>,
    /// The last fetch failed (the list is as it was before).
    error: Option<String>,
    /// Joined since the fetch was asked (kept if its list hasn't them).
    added: BTreeSet<WorkspaceId>,
    /// Gone since the fetch was asked (dropped if its list has them).
    removed: BTreeSet<WorkspaceId>,
    /// Gone, for the engine to forget their channels.
    gone: Vec<WorkspaceId>,
    /// The latest move of the rail on its way.
    reordering: Option<CommandId>,
    /// Leaves on their way.
    leaving: BTreeSet<CommandId>,
    /// The latest move failed: fetch the list again.
    stale: bool,
}

impl Workspaces {
    /// In rail order: as the person put them, workspaces joined since at
    /// the end.
    #[must_use]
    pub fn list(&self) -> &[Workspace] {
        &self.list
    }

    /// One by id.
    #[must_use]
    pub fn get(&self, id: WorkspaceId) -> Option<&Workspace> {
        self.list.iter().find(|w| w.id == id)
    }

    /// Who may create workspaces, once the server has said.
    #[must_use]
    pub fn policy(&self) -> Option<WorkspacePolicy> {
        self.policy
    }

    /// The server has answered at least once since signing in.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.policy.is_some()
    }

    /// Asked, not yet answered.
    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    /// Why the last fetch failed, if it did.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn asked(&mut self, id: CommandId) {
        self.fetching = Some(id);
        self.added.clear();
        self.removed.clear();
    }

    /// Forgets everything (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The list an earlier run kept (O5), shown until the server's
    /// replaces it: workspaces it no longer lists then go, as if left.
    /// The policy stays unknown until the server says. Only into a store
    /// that knows nothing yet; true if it changed.
    pub fn restore(&mut self, list: Vec<Workspace>) -> bool {
        if *self != Self::default() || list.is_empty() {
            return false;
        }
        self.list = list;
        true
    }

    /// Puts the rail in `order` here at once (those named first, as named;
    /// the rest after, as they were): true if it changed. Send it, then
    /// [`Workspaces::asked_reorder`].
    pub fn reorder(&mut self, order: &[WorkspaceId]) -> bool {
        self.ordered(order)
    }

    /// Move `id` of the rail went: the latest.
    pub fn asked_reorder(&mut self, id: CommandId) {
        self.reordering = Some(id);
    }

    /// Move `id` is on its way and none was asked after it: sent again, it
    /// undoes nothing newer.
    #[must_use]
    pub fn is_latest_reorder(&self, id: CommandId) -> bool {
        self.reordering == Some(id)
    }

    /// Leave `id` went.
    pub fn asked_leave(&mut self, id: CommandId) {
        self.leaving.insert(id);
    }

    /// The workspaces gone since last taken.
    pub fn take_gone(&mut self) -> Vec<WorkspaceId> {
        std::mem::take(&mut self.gone)
    }

    /// The list should be fetched again (a move of the rail failed).
    pub fn take_stale(&mut self) -> bool {
        std::mem::take(&mut self.stale)
    }

    /// Adds `w` unless it is there already; true if it changed the list.
    fn add(&mut self, w: &Workspace) -> bool {
        self.added.insert(w.id);
        self.removed.remove(&w.id);
        match self.list.iter_mut().find(|have| have.id == w.id) {
            Some(have) if have == w => false,
            Some(have) => {
                have.clone_from(w);
                true
            }
            None => {
                self.list.push(w.clone());
                true
            }
        }
    }

    /// `w` as it is now, if it is one of the person's (when they joined
    /// kept, if `w` doesn't say); true if it changed.
    fn update(&mut self, w: &Workspace) -> bool {
        let Some(have) = self.list.iter_mut().find(|have| have.id == w.id) else {
            return false;
        };
        let joined_at_ms = if w.joined_at_ms == 0 {
            have.joined_at_ms
        } else {
            w.joined_at_ms
        };
        let now = Workspace {
            joined_at_ms,
            ..w.clone()
        };
        if *have == now {
            return false;
        }
        *have = now;
        true
    }

    /// `workspace` is gone; true if it was on the list.
    fn remove(&mut self, workspace: WorkspaceId) -> bool {
        self.added.remove(&workspace);
        self.removed.insert(workspace);
        let before = self.list.len();
        self.list.retain(|w| w.id != workspace);
        let changed = self.list.len() != before;
        if changed {
            self.gone.push(workspace);
        }
        changed
    }

    /// Those in `order` first, as named; the rest after, as they were.
    fn ordered(&mut self, order: &[WorkspaceId]) -> bool {
        let mut rest = std::mem::take(&mut self.list);
        let before: Vec<WorkspaceId> = rest.iter().map(|w| w.id).collect();
        for id in order {
            if let Some(at) = rest.iter().position(|w| w.id == *id) {
                self.list.push(rest.remove(at));
            }
        }
        self.list.extend(rest);
        !self.list.iter().map(|w| w.id).eq(before)
    }

    /// The fetched list: the server's, with what was joined since it was
    /// asked and without what went since.
    fn fetched(&mut self, workspaces: &[Workspace], policy: WorkspacePolicy) -> bool {
        let listed = |id: WorkspaceId| workspaces.iter().any(|n| n.id == id);
        let joined_since: Vec<Workspace> = self
            .list
            .iter()
            .filter(|w| self.added.contains(&w.id) && !listed(w.id))
            .cloned()
            .collect();
        let gone: Vec<WorkspaceId> = self
            .list
            .iter()
            .filter(|w| !self.added.contains(&w.id) && !listed(w.id))
            .map(|w| w.id)
            .collect();
        let before = (self.list.clone(), self.policy);
        self.gone.extend(gone);
        self.list = workspaces
            .iter()
            .filter(|w| !self.removed.contains(&w.id))
            .cloned()
            .collect();
        self.list.extend(joined_since);
        self.policy = Some(policy);
        self.error = None;
        before != (self.list.clone(), self.policy)
    }

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        if self.fetching == Some(id) {
            self.fetching = None;
            return match result {
                Ok(Reply::Directory(DirectoryReply::MyWorkspaces { workspaces, policy })) => {
                    self.fetched(workspaces, *policy)
                }
                Ok(_) => false,
                Err(e) => {
                    self.error = Some(e.message().to_owned());
                    true
                }
            };
        }
        let latest_move = self.reordering == Some(id);
        if latest_move {
            self.reordering = None;
        }
        let leave = self.leaving.remove(&id);
        let Ok(Reply::Directory(reply)) = result else {
            // The latest move refused: the server's order comes back.
            self.stale |= latest_move && result.is_err();
            return false;
        };
        match reply {
            DirectoryReply::WorkspaceCreated(w) | DirectoryReply::Joined(w) => self.add(w),
            DirectoryReply::WorkspaceUpdated(w) => self.update(w),
            // An older move's answer: the newer one shows.
            DirectoryReply::WorkspaceOrder(order) => latest_move && self.ordered(order),
            DirectoryReply::Left(left) if leave => self.remove(left.workspace),
            // Someone kicked: one member fewer (0: they were gone already).
            DirectoryReply::Left(left) => {
                match self.list.iter_mut().find(|w| w.id == left.workspace) {
                    Some(w) if left.member_count > 0 && w.member_count != left.member_count => {
                        w.member_count = left.member_count;
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Something the server pushed; true if it changed the list.
    pub fn pushed(&mut self, push: &Push) -> bool {
        match push {
            Push::WorkspaceCreated(w) | Push::WorkspaceJoined(w) => self.add(w),
            Push::WorkspaceUpdated(w) => self.update(w),
            Push::WorkspacesReordered(order) => self.ordered(order),
            // Always the person's own going.
            Push::MemberLeft(left) => self.remove(left.workspace),
            Push::SessionOpened(_)
            | Push::SessionRevoked { .. }
            | Push::PreferencesUpdated(_)
            | Push::LayoutUpdated(_)
            | Push::ProfileUpdated(_)
            | Push::PresenceChanged(_)
            | Push::InviteReceived(_)
            | Push::ChannelCreated(_)
            | Push::CategoryCreated(_)
            | Push::MessagePosted(..)
            | Push::ChannelHeadAdvanced(_)
            | Push::ChannelUpdated(_)
            | Push::ChannelArchived(_)
            | Push::ChannelJoined(_)
            | Push::ChannelLeft(_)
            | Push::ChannelHidden(_)
            | Push::DmUpdated(_)
            | Push::DmLeft { .. }
            | Push::ThreadFollowing(_)
            | Push::ForumPostCreated(_)
            | Push::ForumPostUpdated(_)
            | Push::ForumTagsUpdated(_)
            | Push::MessageEdited(_)
            | Push::MessageDeleted(_)
            | Push::ReactionAdded(_)
            | Push::ReactionRemoved(_)
            | Push::MessagePinned(_)
            | Push::MessageUnpinned(_)
            | Push::SavedUpdated(_)
            | Push::ScheduledUpdated(_)
            | Push::HeldMessageUpdated(_)
            | Push::ThreadStarted(_)
            | Push::ThreadUpdated(_)
            | Push::TypingStarted(_)
            | Push::DraftUpdated(_)
            | Push::LinkCardsUpdated(_)
            | Push::ReadState(_)
            | Push::Access(_)
            | Push::Compliance(_) => false,
        }
    }
}

#[cfg(test)]
mod tests;
