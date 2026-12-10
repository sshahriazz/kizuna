//! Effective permissions and rules screening (slices 10.3, 10.6;
//! `apps/kizuna/src/workspaces/permissions.rs`, `screening.rs`): what the
//! mock person may do and why not, worked out from the roles, grants,
//! lists, timeouts, mutes and screening as the schema's rules say
//! (`contracts/authz/schema.zed`).

use kizuna_contract_access::screening as wire;
use kizuna_contract_conversation::Posters;

use super::{MockBackend, screens_by_default};
use crate::backend::access::{CAPABILITIES, CHANNEL_PERMISSIONS};
use crate::backend::{
    AccessLevel, AccessReply, ApiError, Because, ChannelId, ChannelPermissions, Denied,
    EffectivePermissions, RulesScreening, ScreeningChange, Workspace, WorkspaceId,
};
use crate::mock::ME_ID;
use crate::mock_backend::directory::invalid;

/// What a mute takes in its channel (and waiting to agree to the rules,
/// in every channel).
const MUTED: [&str; 4] = ["post", "react", "pin", "mention_everyone"];

/// Why `permission` isn't allowed, given the timeout, the rules still to
/// agree to and a mute (the server's `why_not`).
fn why_not(
    permission: &str,
    (timed_out, awaiting): (Option<i64>, bool),
    muted: Option<i64>,
) -> Denied {
    let (because, until_ms) = if permission != "view" && timed_out.is_some() {
        (Because::TimedOut, timed_out)
    } else if awaiting && MUTED.contains(&permission) {
        (Because::RulesNotAgreed, None)
    } else if muted.is_some() && MUTED.contains(&permission) {
        (Because::Muted, muted)
    } else {
        (Because::NotGranted, None)
    };
    Denied {
        name: permission.to_owned(),
        because,
        until_ms,
    }
}

impl MockBackend {
    /// What the mock person may do in `channel` of `w` (seen at `level`),
    /// of [`CHANNEL_PERMISSIONS`] in its order, as the schema says.
    fn allowed_in(&self, w: &Workspace, level: AccessLevel, blocked: bool) -> Vec<&'static str> {
        let can = |capability| self.can(w, ME_ID, capability);
        let manage = level == AccessLevel::Manage;
        let post = manage || (level >= AccessLevel::Post && !blocked);
        let manage_messages = manage || can("manage_messages");
        let yes = [
            true,
            post,
            !blocked,
            manage_messages || (post && can("pin_messages")),
            manage_messages,
            manage || (post && can("mention_everyone")),
            manage || can("timeout_members"),
            manage,
        ];
        CHANNEL_PERMISSIONS
            .into_iter()
            .zip(yes)
            .filter_map(|(name, yes)| yes.then_some(name))
            .collect()
    }

    /// `access.fetch_effective_permissions`: any member's, for the
    /// workspace and each channel of it they can see.
    pub(super) fn effective_permissions(
        &mut self,
        workspace: WorkspaceId,
    ) -> Result<AccessReply, ApiError> {
        let w = self.member_here(workspace)?;
        let owner = w.owner_id == ME_ID;
        let timed_out = self.timed_out(w.id, ME_ID).filter(|_| !owner);
        let awaiting = !owner && self.access.awaiting.contains(&w.id);
        let (cap_because, cap_until) = match timed_out {
            Some(until) => (Because::TimedOut, Some(until)),
            None => (Because::NotGranted, None),
        };
        let seen: Vec<(ChannelId, Posters)> = self
            .channels
            .get(&w.id)
            .map(|s| s.channels.iter().map(|(c, p)| (c.id, *p)).collect())
            .unwrap_or_default();
        let mut channels = Vec::with_capacity(seen.len());
        for (channel, posters) in seen {
            self.make_list(&w, channel, posters);
            let Some(level) = self.level_in(&w, channel, ME_ID) else {
                continue;
            };
            let muted = self
                .access
                .mutes
                .iter()
                .find(|m| m.channel == channel && m.person == ME_ID)
                .and_then(|m| m.until_ms)
                .filter(|until| *until > self.now_ms);
            let blocked = timed_out.is_some() || awaiting || muted.is_some();
            let allowed = self.allowed_in(&w, level, blocked);
            channels.push(ChannelPermissions {
                channel,
                allowed: allowed.iter().map(|p| (*p).to_owned()).collect(),
                denied: CHANNEL_PERMISSIONS
                    .into_iter()
                    .filter(|p| !allowed.contains(p))
                    .map(|p| why_not(p, (timed_out, awaiting), muted))
                    .collect(),
            });
        }
        Ok(AccessReply::Permissions(EffectivePermissions {
            workspace: w.id,
            owner,
            my_position: self.position(&w, ME_ID),
            capabilities: CAPABILITIES
                .into_iter()
                .filter(|c| self.can(&w, ME_ID, c))
                .map(str::to_owned)
                .collect(),
            denied: CAPABILITIES
                .into_iter()
                .filter(|c| !self.can(&w, ME_ID, c))
                .map(|c| Denied {
                    name: c.to_owned(),
                    because: cap_because,
                    until_ms: cap_until,
                })
                .collect(),
            channels,
        }))
    }

    /// `w`'s screening as the mock person sees it: the rules in the chosen
    /// channel while it is there, else the one named "rules".
    fn screening_of(&self, w: &Workspace) -> RulesScreening {
        let (enabled, chosen) = self
            .access
            .screening
            .get(&w.id)
            .copied()
            .unwrap_or_else(|| (screens_by_default(w), None));
        let channels = self.channels.get(&w.id).map(|s| s.channels.as_slice());
        let channels = channels.unwrap_or_default();
        let rules_channel = chosen
            .filter(|id| channels.iter().any(|(c, _)| c.id == *id))
            .or_else(|| {
                channels
                    .iter()
                    .find(|(c, _)| c.name == wire::RULES_CHANNEL_NAME)
                    .map(|(c, _)| c.id)
            });
        RulesScreening {
            workspace: w.id,
            enabled,
            rules_channel,
            awaiting: self.access.awaiting.contains(&w.id),
            agreed_at_ms: self.access.agreed.get(&w.id).copied(),
        }
    }

    /// `access.fetch_rules_screening`: any member's.
    pub(super) fn fetch_rules_screening(
        &mut self,
        workspace: WorkspaceId,
    ) -> Result<AccessReply, ApiError> {
        let w = self.member_here(workspace)?;
        Ok(AccessReply::Screening(self.screening_of(&w)))
    }

    /// `id` as a channel of `w` that everyone there sees (the base role is
    /// on its list).
    fn everyones_channel(&mut self, w: &Workspace, id: ChannelId) -> Result<ChannelId, ApiError> {
        let posters = self
            .channels
            .get(&w.id)
            .and_then(|s| s.channels.iter().find(|(c, _)| c.id == id))
            .map(|(_, p)| *p)
            .ok_or_else(|| invalid(wire::BAD_RULES_CHANNEL))?;
        self.make_list(w, id, posters);
        if self.list_of(w, id).is_private {
            return Err(invalid(wire::BAD_RULES_CHANNEL));
        }
        Ok(id)
    }

    /// `access.update_rules_screening`: those who manage the workspace;
    /// what is set changes. Turned off, those still waiting are let in.
    pub(super) fn update_rules_screening(
        &mut self,
        change: &ScreeningChange,
    ) -> Result<AccessReply, ApiError> {
        let w = self.allowed(change.workspace, "manage_workspace", wire::NO_SCREENING)?;
        let (was_on, was_chosen) = self
            .access
            .screening
            .get(&w.id)
            .copied()
            .unwrap_or_else(|| (screens_by_default(&w), None));
        let chosen = match change.rules_channel {
            None => was_chosen,
            Some(None) => None,
            Some(Some(id)) => Some(self.everyones_channel(&w, id)?),
        };
        let enabled = change.enabled.unwrap_or(was_on);
        self.access.screening.insert(w.id, (enabled, chosen));
        if !enabled && self.access.awaiting.remove(&w.id) {
            self.permissions_changed(w.id);
        }
        Ok(AccessReply::Screening(self.screening_of(&w)))
    }

    /// `access.agree_to_rules`: any member's; agreed already, or never
    /// asked, nothing changes.
    pub(super) fn agree_to_rules(
        &mut self,
        workspace: WorkspaceId,
    ) -> Result<AccessReply, ApiError> {
        let w = self.member_here(workspace)?;
        if self.access.awaiting.remove(&w.id) {
            self.access.agreed.insert(w.id, self.now_ms);
            self.permissions_changed(w.id);
        }
        Ok(AccessReply::Screening(self.screening_of(&w)))
    }
}
