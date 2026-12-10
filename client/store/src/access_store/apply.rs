//! What answers and events do to the access store: each change reports the
//! workspace only when what views read there changed (loaded, loading,
//! failed), so a view redraws for nothing else.

use kizuna_client_core::backend::{
    AccessPush, AccessReply, AutomodRules, BackendError, Ban, Bans, ChannelAccessChange,
    ChannelMute, CommandId, MemberRoles, Push, Reply, Role, RoleDeleted, Roles, RulesScreening,
    Subject, Timeout, WorkspaceGrant, WorkspaceId,
};

use super::{Access, Fetch, Place};

impl Access {
    /// The server's answer to command `id`: the workspace whose access
    /// changed (or whose loading stopped), if one did.
    pub fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<WorkspaceId> {
        let fetch = self.fetching.remove(&id);
        let stopped = fetch.filter(|f| !self.fetching(*f)).map(Fetch::workspace);
        let mut changed = None;
        match result {
            Ok(Reply::Access(reply)) => {
                if let Some(f) = fetch
                    && self.errors.remove(&f).is_some()
                {
                    changed = Some(f.workspace());
                }
                changed = self.answer(reply, fetch).or(changed);
            }
            Err(e) => {
                if let Some(f) = fetch {
                    self.errors.insert(f, e.message().to_owned());
                    changed = Some(f.workspace());
                }
            }
            Ok(_) => {}
        }
        changed.or(stopped)
    }

    /// Something the server pushed: the workspace whose access changed, if
    /// one did. `access.permissions_changed` changes nothing shown: what
    /// it leaves stale is fetched again ([`Access::take_stale`]).
    pub fn pushed(&mut self, push: &Push) -> Option<WorkspaceId> {
        let Push::Access(push) = push else {
            return None;
        };
        let (workspace, changed) = match push {
            AccessPush::RoleCreated(r) | AccessPush::RoleUpdated(r) => {
                (r.workspace, self.role_now(r))
            }
            AccessPush::RoleDeleted(d) => (d.workspace, self.role_gone(*d)),
            AccessPush::RoleAssigned(m) | AccessPush::RoleUnassigned(m) => {
                (m.workspace, self.held_now(m))
            }
            AccessPush::GrantSet(g) => (g.workspace, self.grant_now(g, true)),
            AccessPush::GrantRemoved(g) => (g.workspace, self.grant_now(g, false)),
            AccessPush::ChannelAccessSet(c) | AccessPush::ChannelAccessRemoved(c) => {
                (c.workspace, self.list_changed(c))
            }
            AccessPush::MemberMuted(m) | AccessPush::MemberUnmuted(m) => {
                (m.workspace, self.mute_now(m))
            }
            AccessPush::MemberBanned(b) | AccessPush::MemberUnbanned(b) => {
                (b.workspace, self.ban_now(b))
            }
            AccessPush::MemberTimedOut(t) | AccessPush::TimeoutEnded(t) => {
                (t.workspace, self.timeout_now(t))
            }
            AccessPush::AutomodUpdated(a) => (a.workspace, self.automod_now(a)),
            AccessPush::RulesScreeningUpdated(s) => (s.workspace, self.screening_now(s)),
            AccessPush::PermissionsChanged { workspace } => {
                self.permissions_changed(*workspace);
                (*workspace, false)
            }
        };
        changed.then_some(workspace)
    }

    /// What the person may do in `workspace` may have changed: what is
    /// loaded (or on its way) of it and of the screening goes stale.
    fn permissions_changed(&mut self, workspace: WorkspaceId) {
        let wanted = |a: &Self, f: Fetch| {
            a.fetching(f)
                || match f {
                    Fetch::Permissions(w) => a.permissions(w).is_some(),
                    _ => a.screening(workspace).is_some(),
                }
        };
        for f in [Fetch::Permissions(workspace), Fetch::Screening(workspace)] {
            if wanted(self, f) {
                self.stale.insert(f);
            }
        }
    }

    fn place(&mut self, workspace: WorkspaceId) -> &mut Place {
        self.places.entry(workspace).or_default()
    }

    fn roles_mut(&mut self, workspace: WorkspaceId) -> Option<&mut Roles> {
        self.places.get_mut(&workspace)?.roles.as_mut()
    }

    fn bans_mut(&mut self, workspace: WorkspaceId) -> Option<&mut Bans> {
        self.places.get_mut(&workspace)?.bans.as_mut()
    }

    /// An access answer kept: the workspace, if what shows changed
    /// (`fetch`: the fetch it answers, if one; a fetch's answer that no
    /// fetch waits for, of a workspace since forgotten, is dropped).
    fn answer(&mut self, reply: &AccessReply, fetch: Option<Fetch>) -> Option<WorkspaceId> {
        let asked = fetch.is_some();
        let (workspace, changed) = match reply {
            AccessReply::Roles(r) if asked => {
                let mut r = r.clone();
                r.sort();
                let w = r.workspace;
                self.place(w).roles = Some(r);
                (w, true)
            }
            AccessReply::ChannelAccess(l) if asked => {
                self.lists.insert(l.channel, l.clone());
                (l.workspace, true)
            }
            AccessReply::Bans(b) if asked => {
                let next = fetch == Some(Fetch::MoreBans(b.workspace));
                self.bans_page(b, next);
                (b.workspace, true)
            }
            AccessReply::Permissions(p) if asked => {
                self.place(p.workspace).permissions = Some(p.clone());
                (p.workspace, true)
            }
            AccessReply::Roles(_)
            | AccessReply::ChannelAccess(_)
            | AccessReply::Bans(_)
            | AccessReply::Permissions(_) => return None,
            AccessReply::Role(r) => (r.workspace, self.role_now(r)),
            AccessReply::RoleDeleted(d) => (d.workspace, self.role_gone(*d)),
            AccessReply::MemberRoles(m) => (m.workspace, self.held_now(m)),
            AccessReply::Granted(g) => (g.workspace, self.grant_now(g, true)),
            AccessReply::Revoked(g) => (g.workspace, self.grant_now(g, false)),
            AccessReply::ChannelAccessChanged(c) => (c.workspace, self.list_changed(c)),
            AccessReply::Mute(m) => (m.workspace, self.mute_now(m)),
            AccessReply::Ban(b) => (b.workspace, self.ban_now(b)),
            AccessReply::Timeout(t) => (t.workspace, self.timeout_now(t)),
            AccessReply::Automod(a) => (a.workspace, self.automod_now(a)),
            AccessReply::Screening(s) => (s.workspace, self.screening_now(s)),
        };
        changed.then_some(workspace)
    }

    /// A role made or changed, in the roles loaded.
    fn role_now(&mut self, role: &Role) -> bool {
        let Some(roles) = self.roles_mut(role.workspace) else {
            return false;
        };
        let at = roles.roles.iter().position(|r| r.id == role.id);
        match at.and_then(|i| roles.roles.get_mut(i)) {
            Some(have) if *have == *role => return false,
            Some(have) => *have = role.clone(),
            None => roles.roles.push(role.clone()),
        }
        roles.sort();
        true
    }

    /// A role deleted: from the roles, their grants, who held it and the
    /// lists loaded.
    fn role_gone(&mut self, gone: RoleDeleted) -> bool {
        let who = Subject::Role(gone.role);
        let mut changed = false;
        if let Some(place) = self.places.get_mut(&gone.workspace) {
            if let Some(roles) = place.roles.as_mut() {
                let had = roles.roles.len() + roles.grants.len();
                roles.roles.retain(|r| r.id != gone.role);
                roles.grants.retain(|g| g.to != who);
                changed |= had != roles.roles.len() + roles.grants.len();
            }
            for held in place.held.values_mut() {
                let had = held.len();
                held.retain(|h| h.role != gone.role);
                changed |= had != held.len();
            }
        }
        for list in self.lists.values_mut() {
            let had = list.entries.len();
            list.entries.retain(|e| e.who != who);
            changed |= had != list.entries.len();
        }
        changed
    }

    /// The roles someone holds now (kept whatever else is loaded: the
    /// member panel shows them).
    fn held_now(&mut self, m: &MemberRoles) -> bool {
        let held = &mut self.place(m.workspace).held;
        if held.get(&m.person) == Some(&m.roles) {
            return false;
        }
        held.insert(m.person, m.roles.clone());
        true
    }

    /// A grant set (`on`) or removed, in the grants loaded.
    fn grant_now(&mut self, grant: &WorkspaceGrant, on: bool) -> bool {
        let Some(roles) = self.roles_mut(grant.workspace) else {
            return false;
        };
        let same = |g: &WorkspaceGrant| g.capability == grant.capability && g.to == grant.to;
        let at = roles.grants.iter().position(same);
        match (at.and_then(|i| roles.grants.get_mut(i)), on) {
            (Some(have), true) if *have == *grant => false,
            (Some(have), true) => {
                *have = grant.clone();
                true
            }
            (None, true) => {
                roles.grants.push(grant.clone());
                true
            }
            (Some(_), false) => {
                roles.grants.retain(|g| !same(g));
                true
            }
            (None, false) => false,
        }
    }

    fn list_changed(&mut self, change: &ChannelAccessChange) -> bool {
        self.lists
            .get_mut(&change.channel)
            .is_some_and(|l| l.apply(change))
    }

    fn mute_now(&mut self, mute: &ChannelMute) -> bool {
        self.lists
            .get_mut(&mute.channel)
            .is_some_and(|l| l.apply_mute(mute))
    }

    /// A ban made (or made again) or lifted, in the bans loaded: a ban in
    /// force goes first.
    fn ban_now(&mut self, ban: &Ban) -> bool {
        let Some(bans) = self.bans_mut(ban.workspace) else {
            return false;
        };
        let in_force = ban.lifted_at_ms.is_none() && ban.banned_at_ms != 0;
        if in_force && bans.bans.first() == Some(ban) {
            return false;
        }
        let had = bans.bans.len();
        bans.bans.retain(|b| b.person != ban.person);
        let gone = u32::from(had != bans.bans.len());
        bans.total = bans.total.saturating_sub(gone);
        if in_force {
            bans.bans.insert(0, ban.clone());
            bans.total = bans.total.saturating_add(1);
        }
        in_force || gone > 0
    }

    /// A timeout set or ended, in the timeouts loaded.
    fn timeout_now(&mut self, timeout: &Timeout) -> bool {
        let Some(bans) = self.bans_mut(timeout.workspace) else {
            return false;
        };
        let same = |t: &Timeout| t.person == timeout.person;
        let at = bans.timeouts.iter().position(same);
        match (at.and_then(|i| bans.timeouts.get_mut(i)), timeout.until_ms) {
            (Some(have), Some(_)) if *have == *timeout => false,
            (Some(have), Some(_)) => {
                *have = timeout.clone();
                true
            }
            (None, Some(_)) => {
                bans.timeouts.push(timeout.clone());
                true
            }
            (Some(_), None) => {
                bans.timeouts.retain(|t| !same(t));
                true
            }
            (None, None) => false,
        }
    }

    fn automod_now(&mut self, rules: &AutomodRules) -> bool {
        let automod = &mut self.place(rules.workspace).automod;
        let changed = automod.as_ref() != Some(rules);
        *automod = Some(rules.clone());
        changed
    }

    fn screening_now(&mut self, screening: &RulesScreening) -> bool {
        let now = &mut self.place(screening.workspace).screening;
        let changed = *now != Some(*screening);
        *now = Some(*screening);
        changed
    }

    /// A page of bans: the first replaces what was loaded, the next adds.
    fn bans_page(&mut self, page: &Bans, next: bool) {
        let place = self.place(page.workspace);
        match place.bans.as_mut() {
            Some(have) if next => {
                have.bans.extend(page.bans.iter().cloned());
                have.more = page.more;
                have.total = page.total;
                have.timeouts.clone_from(&page.timeouts);
            }
            _ => place.bans = Some(page.clone()),
        }
    }
}
