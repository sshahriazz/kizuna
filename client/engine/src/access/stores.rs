//! What the backend's events do to the access store (C20), and its fetches.
//!
//! `access.permissions_changed` is a hint (the contract's): what the
//! person may do there is fetched again (with the screening, if loaded),
//! and so is the workspace's channel list if it was asked for (a channel
//! may have come into sight or gone out of it).

use kizuna_client_core::backend::{
    AccessPush, BackendError, BansQuery, CommandId, MemberPage, Moment, Push, Reply, WorkspaceId,
};
use kizuna_client_store::{Access, Fetch, MemberListGroup};

use crate::requests::access as requests;
use crate::{Engine, Outcome, Topic};

impl Engine {
    /// What is loaded of access, with loading and failure
    /// ([`crate::Topic::Access`], one per workspace).
    #[must_use]
    pub fn access(&self) -> &Access {
        &self.access
    }

    /// `page`'s members in the member list's groups at `now_ms` (the
    /// host's wall clock; the catalog's `member_list_groups`): under the
    /// most senior hoisted role each holds, by `workspace`'s roles once
    /// loaded, online first ([`crate::Topic::Access`],
    /// [`crate::Topic::Presence`]).
    #[must_use]
    pub fn member_list_groups<'a>(
        &'a self,
        workspace: WorkspaceId,
        page: &'a MemberPage,
        now_ms: i64,
    ) -> Vec<MemberListGroup<'a>> {
        let roles = self
            .access
            .roles(workspace)
            .map_or(&[][..], |r| r.roles.as_slice());
        kizuna_client_store::member_list_groups(page, roles, |p| self.presences.shown(p, now_ms))
    }

    /// Sends `fetch`'s command; unchanged when there is no next page of
    /// bans, or one is on its way already.
    pub(crate) fn fetch_access(&mut self, fetch: Fetch, now: Moment) -> Outcome {
        let command = match fetch {
            Fetch::Roles(w) => requests::fetch_roles(w),
            Fetch::Permissions(w) => requests::fetch_permissions(w),
            Fetch::Screening(w) => requests::fetch_rules_screening(w),
            Fetch::Automod(w) => requests::fetch_automod_rules(w),
            Fetch::Bans(w) => requests::fetch_bans(BansQuery::first(w)),
            Fetch::MoreBans(w) => {
                let busy = self.access.fetching(Fetch::Bans(w)) || self.access.fetching(fetch);
                match self.access.bans(w).and_then(|b| b.next(0)) {
                    Some(query) if !busy => requests::fetch_bans(query),
                    _ => return Outcome::Unchanged,
                }
            }
            Fetch::ChannelAccess { channel, .. } => requests::fetch_channel_access(channel),
        };
        let id = self.send(command, now);
        if self.access.asked(id, fetch) {
            self.topics.mark(Topic::Access(fetch.workspace()));
        }
        Outcome::Sent(id)
    }

    /// Command `id`'s answer, for the access store.
    pub(crate) fn access_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) {
        if let Some(workspace) = self.access.replied(id, result) {
            self.topics.mark(Topic::Access(workspace));
        }
        self.refetch_access(now);
    }

    /// Something the server pushed, for the access store; told that what
    /// the person may do changed, the workspace's channels are fetched
    /// again too, if asked for.
    pub(crate) fn access_pushed(&mut self, push: &Push, now: Moment) {
        if let Some(workspace) = self.access.pushed(push) {
            self.topics.mark(Topic::Access(workspace));
        }
        if let Push::Access(AccessPush::PermissionsChanged { workspace }) = push
            && self.channels.workspaces().any(|w| w == *workspace)
        {
            self.ask_channels(*workspace, now);
        }
        self.refetch_access(now);
    }

    /// A signed-in connection opened: everything loaded is fetched again
    /// (bans from their first page).
    pub(crate) fn access_welcomed(&mut self, now: Moment) {
        for fetch in self.access.reconnected() {
            self.fetch_access(fetch, now);
        }
    }

    /// Forgets access (someone else, or nobody, is signed in).
    pub(crate) fn forget_access(&mut self) {
        for workspace in self.access.clear() {
            self.topics.mark(Topic::Access(workspace));
        }
    }

    /// Forgets `workspace`'s access (left, or gone).
    pub(crate) fn forget_access_of(&mut self, workspace: WorkspaceId) {
        if self.access.forget(workspace) {
            self.topics.mark(Topic::Access(workspace));
        }
    }

    /// What `access.permissions_changed` left stale goes again, once the
    /// fetch on its way (if any) is answered.
    fn refetch_access(&mut self, now: Moment) {
        for fetch in self.access.take_stale() {
            self.fetch_access(fetch, now);
        }
    }
}
