//! Bans, timeouts and automod (slices 10.4, 10.5;
//! `apps/kizuna/src/workspaces/moderation.rs`, `automod.rs`), checked in
//! the server's order. The person sanctioned hears it, never the mock
//! person (they can't be).

use std::cmp::Reverse;

use kizuna_contract_access::moderation as wire;

use super::{MockBackend, live};
use crate::backend::access::limits::{BANS_PAGE_DEFAULT, BANS_PAGE_MAX};
use crate::backend::{
    AccessReply, ApiError, AutomodChange, AutomodRules, Ban, Bans, BansQuery, PersonId, Timeout,
    Workspace, WorkspaceId, WorkspaceKind,
};
use crate::mock::ME_ID;
use crate::mock_backend::directory::{forbidden, invalid};

/// A ban as the server tells of one it has no row for.
fn no_ban(workspace: WorkspaceId, person: PersonId) -> Ban {
    Ban {
        workspace,
        person,
        reason: String::new(),
        banned_by: None,
        banned_at_ms: 0,
        lifted_at_ms: None,
        username: String::new(),
        display_name: String::new(),
        deleted_messages: 0,
    }
}

impl MockBackend {
    /// The server's `may_sanction`: a member who may `capability` (else
    /// `FORBIDDEN` with `refusal`), of someone else who isn't the owner and
    /// is below them (unless they own it).
    fn may_sanction(
        &mut self,
        workspace: WorkspaceId,
        target: PersonId,
        capability: &str,
        refusal: &str,
    ) -> Result<Workspace, ApiError> {
        let w = self.access_ws(workspace, refusal)?;
        if !self.can(&w, ME_ID, capability) {
            return Err(forbidden(refusal));
        }
        if target == ME_ID || target == w.owner_id {
            return Err(forbidden(wire::SANCTION_ABOVE));
        }
        if w.owner_id != ME_ID && self.position(&w, ME_ID) <= self.position(&w, target) {
            return Err(forbidden(wire::SANCTION_ABOVE));
        }
        Ok(w)
    }

    /// One of the mock person's workspaces where they may `capability`;
    /// else `FORBIDDEN` with `refusal`.
    pub(super) fn allowed(
        &mut self,
        workspace: WorkspaceId,
        capability: &str,
        refusal: &str,
    ) -> Result<Workspace, ApiError> {
        let w = self.access_ws(workspace, refusal)?;
        if self.can(&w, ME_ID, capability) {
            Ok(w)
        } else {
            Err(forbidden(refusal))
        }
    }

    /// `access.ban_member`: the reason, then who may. They leave the
    /// workspace (counted out, as kicking does). Banned already: the same
    /// answer, nothing more done. Messages are not deleted here.
    pub(super) fn ban_member(
        &mut self,
        workspace: WorkspaceId,
        person: PersonId,
        reason: &str,
    ) -> Result<AccessReply, ApiError> {
        let reason = crate::backend::access::reason(reason).map_err(invalid)?;
        let w = self.may_sanction(workspace, person, "ban_members", wire::NO_BAN)?;
        let ban = Ban {
            reason: reason.to_owned(),
            banned_by: Some(ME_ID),
            banned_at_ms: self.now_ms,
            ..no_ban(w.id, person)
        };
        let banned = self
            .access
            .bans
            .iter()
            .any(|b| b.workspace == w.id && b.person == person && b.lifted_at_ms.is_none());
        if banned {
            return Ok(AccessReply::Ban(ban));
        }
        if self.is_member(w.id, person)
            && let Some(kept) = self.workspaces.iter_mut().find(|k| k.id == w.id)
        {
            kept.member_count = kept.member_count.saturating_sub(1);
        }
        self.access.held.remove(&(w.id, person));
        self.access.bans.push(ban.clone());
        Ok(AccessReply::Ban(ban))
    }

    /// `access.unban_member`: those who may ban; not banned, nothing
    /// changes (and the answer says only whom).
    pub(super) fn unban_member(
        &mut self,
        workspace: WorkspaceId,
        person: PersonId,
    ) -> Result<AccessReply, ApiError> {
        let w = self.allowed(workspace, "ban_members", wire::NO_BAN)?;
        let now = self.now_ms;
        let lifted = self
            .access
            .bans
            .iter_mut()
            .find(|b| b.workspace == w.id && b.person == person && b.lifted_at_ms.is_none())
            .map(|b| {
                b.lifted_at_ms = Some(now);
                Ban {
                    deleted_messages: 0,
                    ..b.clone()
                }
            });
        Ok(AccessReply::Ban(
            lifted.unwrap_or_else(|| no_ban(w.id, person)),
        ))
    }

    /// `access.timeout_member` (for `span` ms; the reason and length
    /// first, then who may, then whether they are a member), or
    /// `end_timeout` (`None`: who may; none in force, nothing changes).
    pub(super) fn timeout_member(
        &mut self,
        workspace: WorkspaceId,
        person: PersonId,
        span: Option<i64>,
        reason: &str,
    ) -> Result<AccessReply, ApiError> {
        let reason = crate::backend::access::reason(reason).map_err(invalid)?;
        let w = self.may_sanction(workspace, person, "timeout_members", wire::NO_TIMEOUT)?;
        if span.is_some() && !self.in_ws(&w, person) {
            return Err(forbidden(kizuna_contract_directory::NOT_A_MEMBER));
        }
        let timeout = Timeout {
            workspace: w.id,
            person,
            until_ms: span.map(|span| self.now_ms.saturating_add(span)),
            reason: if span.is_some() {
                reason.to_owned()
            } else {
                String::new()
            },
            set_by: Some(ME_ID),
        };
        self.access
            .timeouts
            .retain(|t| !(t.workspace == w.id && t.person == person));
        if timeout.until_ms.is_some() {
            self.access.timeouts.push(timeout.clone());
        }
        Ok(AccessReply::Timeout(timeout))
    }

    /// `access.fetch_bans`: those who may ban; a page of the bans in force
    /// (newest first, with who they are) and every timeout in force.
    pub(super) fn fetch_bans(&mut self, query: &BansQuery) -> Result<AccessReply, ApiError> {
        let w = self.allowed(query.workspace, "ban_members", wire::NO_BAN)?;
        if query.before.is_some_and(|(ms, _)| ms == 0) {
            return Err(invalid(wire::BAD_CURSOR));
        }
        let limit = match query.limit {
            0 => BANS_PAGE_DEFAULT,
            n => n.min(BANS_PAGE_MAX),
        };
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let mut bans: Vec<Ban> = self
            .access
            .bans
            .iter()
            .filter(|b| b.workspace == w.id && b.lifted_at_ms.is_none())
            .cloned()
            .collect();
        bans.sort_by_key(|b| Reverse((b.banned_at_ms, b.person)));
        let total = u32::try_from(bans.len()).unwrap_or(u32::MAX);
        let mut page: Vec<Ban> = bans
            .into_iter()
            .filter(|b| {
                query
                    .before
                    .is_none_or(|before| (b.banned_at_ms, b.person) < before)
            })
            .take(limit.saturating_add(1))
            .map(|b| {
                let who = crate::mock::person_with_id(b.person);
                Ban {
                    username: who.map(|p| p.username.to_owned()).unwrap_or_default(),
                    display_name: who.map(|p| p.name.to_owned()).unwrap_or_default(),
                    deleted_messages: 0,
                    ..b
                }
            })
            .collect();
        let more = page.len() > limit;
        page.truncate(limit);
        Ok(AccessReply::Bans(Bans {
            workspace: w.id,
            bans: page,
            more,
            total,
            timeouts: self
                .access
                .timeouts
                .iter()
                .filter(|t| t.workspace == w.id && live(t.until_ms, self.now_ms))
                .cloned()
                .collect(),
        }))
    }

    /// `w`'s automod rules: as set, else its kind's (a community blocks
    /// links from new members).
    fn automod_of(&self, w: &Workspace) -> AutomodRules {
        self.access
            .automod
            .get(&w.id)
            .cloned()
            .unwrap_or_else(|| AutomodRules {
                workspace: w.id,
                block_links_from_new_members: w.kind == WorkspaceKind::Community,
                new_member_minutes: wire::NEW_MEMBER_MINUTES_DEFAULT,
                word_filter_enabled: false,
                words: Vec::new(),
            })
    }

    /// `access.fetch_automod_rules`: those who manage the workspace or
    /// its messages.
    pub(super) fn fetch_automod_rules(
        &mut self,
        workspace: WorkspaceId,
    ) -> Result<AccessReply, ApiError> {
        let w = self.access_ws(workspace, wire::NO_AUTOMOD)?;
        if !self.can(&w, ME_ID, "manage_workspace") && !self.can(&w, ME_ID, "manage_messages") {
            return Err(forbidden(wire::NO_AUTOMOD));
        }
        Ok(AccessReply::Automod(self.automod_of(&w)))
    }

    /// `access.update_automod`: who may first, then the words and the
    /// new-member time; what is set changes.
    pub(super) fn update_automod(
        &mut self,
        change: &AutomodChange,
    ) -> Result<AccessReply, ApiError> {
        let w = self.allowed(change.workspace, "manage_workspace", wire::NO_AUTOMOD)?;
        let words = change
            .words
            .as_deref()
            .map(wire::checked_words)
            .transpose()
            .map_err(invalid)?;
        if let Some(m) = change.new_member_minutes
            && !(1..=wire::NEW_MEMBER_MINUTES_MAX).contains(&m)
        {
            return Err(invalid(wire::BAD_NEW_MEMBER_MINUTES));
        }
        let before = self.automod_of(&w);
        let after = AutomodRules {
            workspace: w.id,
            block_links_from_new_members: change
                .block_links_from_new_members
                .unwrap_or(before.block_links_from_new_members),
            new_member_minutes: change
                .new_member_minutes
                .unwrap_or(before.new_member_minutes),
            word_filter_enabled: change
                .word_filter_enabled
                .unwrap_or(before.word_filter_enabled),
            words: words.unwrap_or(before.words),
        };
        self.access.automod.insert(w.id, after.clone());
        Ok(AccessReply::Automod(after))
    }
}
