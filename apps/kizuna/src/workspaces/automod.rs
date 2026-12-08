//! Slow mode and automod on the send path, and automod's rules (slice
//! 10.4; `access.fetch_automod_rules`, `access.update_automod`).
//!
//! - **Who is screened:** a message in a workspace channel from someone
//!   without manage or `manage_messages` there (moderators, and the owner,
//!   aren't). DMs aren't screened.
//! - **Slow mode** ([`Screened::Pass`]): the channel's (a thread follows
//!   its parent's), from the place cache. Too soon since the sender's last
//!   message there is refused `RATE_LIMITED` with when to try again; a
//!   send that passes answers when the next may go
//!   (`MessageSent.next_post_at_ms`). Checked again in the send's
//!   transaction under a lock on the person in the channel
//!   ([`Workspaces::still_slowed_in`]): two sends at the same instant
//!   can't both pass.
//! - **Links from new members:** refused (`NO_LINKS_YET`) while the
//!   sender joined less than `new_member_minutes` ago.
//! - **Listed words:** the message is held ([`Screened::Hold`],
//!   [`super::held`]) instead of posted.
//! - **The rules:** a workspace's stored row, else its kind's defaults (a
//!   community blocks links for 10 minutes, owner decision Q4; a team has
//!   none). Cached a minute per workspace; a change here forgets it at
//!   once (TODO(cluster): other nodes keep it up to a minute).

use std::sync::Arc;
use std::time::Duration;

use kizuna_contract_access::moderation::{self as contract, AutomodRules};
use kizuna_contract_authz::{Capability, ChannelPermission};
use kizuna_contract_directory::Kind;
use kizuna_contract_messaging::held as h;
use kizuna_module_access::{AutomodRow, Decision, Store};
use moka::sync::Cache;
use uuid::Uuid;

use super::invites::workspace_id;
use super::{Error, Workspaces, unavailable};

/// Each workspace's stored automod row (`None`: its kind's defaults).
#[derive(Clone)]
pub(super) struct Rules(Cache<Uuid, Option<Arc<AutomodRow>>>);

impl Default for Rules {
    fn default() -> Self {
        Self(
            Cache::builder()
                .max_capacity(10_000)
                .time_to_live(Duration::from_secs(60))
                .build(),
        )
    }
}

/// What screening decided about a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Screened {
    /// Post it; slow mode's next allowed send (Unix ms; 0: no wait).
    Pass { next_post_at_ms: i64 },
    /// Hold it: the listed word it has.
    Hold(String),
}

/// `kind`'s rules when none are stored.
fn defaults(kind: Kind) -> AutomodRow {
    AutomodRow {
        block_links: kind == Kind::Community,
        new_member_minutes: i32::try_from(contract::NEW_MEMBER_MINUTES_DEFAULT).unwrap_or(10),
        word_filter: false,
        words: Vec::new(),
    }
}

fn to_contract(workspace: Uuid, r: &AutomodRow) -> AutomodRules {
    AutomodRules {
        workspace_id: workspace.as_bytes().to_vec(),
        block_links_from_new_members: r.block_links,
        new_member_minutes: u32::try_from(r.new_member_minutes).unwrap_or(0),
        word_filter_enabled: r.word_filter,
        words: r.words.clone(),
    }
}

fn now_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(i64::MAX)
}

/// Whether `d` (a channel's) makes its holder a moderator there: not
/// slowed or screened.
pub(super) fn moderates(d: Decision) -> bool {
    d.allows(ChannelPermission::Manage) || d.allows(ChannelPermission::ManageMessages)
}

impl Workspaces {
    /// `workspace`'s stored automod row, cached.
    async fn stored_rules(&self, workspace: Uuid) -> Result<Option<Arc<AutomodRow>>, Error> {
        if let Some(r) = self.automod.0.get(&workspace) {
            return Ok(r);
        }
        let row = self
            .access
            .store()
            .automod(workspace)
            .await
            .map_err(unavailable)?
            .map(Arc::new);
        self.automod.0.insert(workspace, row.clone());
        Ok(row)
    }

    /// Slow mode and automod for `principal`'s message `text` in `channel`
    /// of `workspace`, whose decision there is `d` (post allowed).
    ///
    /// # Errors
    /// `Slowed` too soon; `Forbidden` (`NO_LINKS_YET`) for a new member's
    /// link; `Unavailable` when a module fails.
    pub(super) async fn screen(
        &self,
        principal: Uuid,
        (workspace, channel): (Uuid, Uuid),
        d: Decision,
        text: &str,
    ) -> Result<Screened, Error> {
        if moderates(d) {
            return Ok(Screened::Pass { next_post_at_ms: 0 });
        }
        let slow = i64::from(self.slowmode_of(channel)) * 1_000;
        let now = now_ms();
        if slow > 0
            && let Some(last) = self
                .messaging
                .last_post_since(channel, principal, now - slow)
                .await
                .map_err(unavailable)?
        {
            let wait = (last + slow - now).clamp(1, i64::from(u32::MAX));
            return Err(Error::Slowed(
                h::SLOWED,
                u32::try_from(wait).unwrap_or(u32::MAX),
            ));
        }
        let stored = self.stored_rules(workspace).await?;
        let links = contract::has_link(text);
        let needs_member = links && stored.as_ref().is_none_or(|r| r.block_links);
        let member = if needs_member {
            self.directory
                .membership(workspace, principal)
                .await
                .map_err(unavailable)?
        } else {
            None
        };
        let rules = match (&stored, &member) {
            (Some(r), _) => Some(r.as_ref().clone()),
            (None, Some(m)) => Some(defaults(m.kind)),
            (None, None) => None,
        };
        if let (Some(r), Some(m)) = (&rules, &member)
            && links
            && r.block_links
            && now - m.joined_at_ms < i64::from(r.new_member_minutes) * 60_000
        {
            return Err(Error::Forbidden(contract::NO_LINKS_YET));
        }
        if let Some(r) = stored.as_deref()
            && r.word_filter
            && let Some(word) = contract::listed_word(text, &r.words)
        {
            return Ok(Screened::Hold(word.to_owned()));
        }
        Ok(Screened::Pass {
            next_post_at_ms: if slow > 0 { now + slow } else { 0 },
        })
    }

    /// Slow mode again, in the send's transaction `conn`: `principal` is
    /// locked in `channel` until it ends, then their last message there is
    /// read, so of two concurrent sends the second waits and is refused.
    /// Only for a send [`Workspaces::screen`] passed with a wait
    /// (`next_post_at_ms > 0`). Answers the next allowed send.
    ///
    /// # Errors
    /// `Slowed` too soon; `Unavailable` when the database fails.
    pub(super) async fn still_slowed_in(
        &self,
        conn: &mut sqlx::PgConnection,
        principal: Uuid,
        channel: Uuid,
    ) -> Result<i64, Error> {
        let slow = i64::from(self.slowmode_of(channel)) * 1_000;
        let now = now_ms();
        if slow == 0 {
            return Ok(0);
        }
        let last = kizuna_module_messaging::Messaging::last_post_locked_in(
            conn,
            channel,
            principal,
            now - slow,
        )
        .await
        .map_err(unavailable)?;
        if let Some(last) = last {
            let wait = (last + slow - now).clamp(1, i64::from(u32::MAX));
            return Err(Error::Slowed(
                h::SLOWED,
                u32::try_from(wait).unwrap_or(u32::MAX),
            ));
        }
        Ok(now + slow)
    }

    /// When `principal` may post in `c` again under its slow mode (Unix
    /// ms; 0: now), whose decision there is `d`.
    ///
    /// # Errors
    /// `Unavailable` when messaging fails.
    pub(super) async fn next_post_at(
        &self,
        principal: Uuid,
        c: &kizuna_module_conversation::Channel,
        d: Decision,
    ) -> Result<i64, Error> {
        let slow = i64::from(c.slowmode_seconds) * 1_000;
        if slow == 0 || moderates(d) {
            return Ok(0);
        }
        let now = now_ms();
        Ok(self
            .messaging
            .last_post_since(c.id, principal, now - slow)
            .await
            .map_err(unavailable)?
            .map_or(0, |last| last + slow))
    }

    /// Why `principal` may not post (in `workspace`, if any): timed out
    /// there (10.4), not agreed to its rules yet (10.6), else the usual
    /// answer (no channel and no permission alike).
    pub(super) async fn cannot_post(&self, principal: Uuid, workspace: Option<Uuid>) -> Error {
        if let Some(ws) = workspace {
            let store = self.access.store();
            if let Ok((Some(_), _)) = store.sanctions(ws, principal).await {
                return Error::Forbidden(contract::TIMED_OUT);
            }
            if let Ok(Some(a)) = store.agreement(ws, principal).await
                && a.waiting()
            {
                return Error::Forbidden(kizuna_contract_access::screening::AGREE_FIRST);
            }
        }
        Error::Forbidden(kizuna_contract_messaging::CANNOT_POST)
    }

    /// The rules of `asked`'s workspace, for those with manage_workspace
    /// or manage_messages.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`NO_AUTOMOD`) otherwise
    /// (a non-member included); `Unavailable` when a module fails.
    pub async fn fetch_automod_rules(
        &self,
        principal: Uuid,
        asked: &contract::FetchAutomodRules,
    ) -> Result<AutomodRules, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let d = self
            .access
            .authorizer()
            .decide(
                principal,
                kizuna_module_access::Resource::Workspace(workspace),
            )
            .await;
        if !d.can(Capability::ManageWorkspace) && !d.can(Capability::ManageMessages) {
            return Err(Error::Forbidden(contract::NO_AUTOMOD));
        }
        let rules = self.rules_of(workspace, principal).await?;
        Ok(to_contract(workspace, &rules))
    }

    /// The rules in force: stored, else the kind's defaults.
    async fn rules_of(&self, workspace: Uuid, principal: Uuid) -> Result<AutomodRow, Error> {
        if let Some(r) = self.stored_rules(workspace).await? {
            return Ok(r.as_ref().clone());
        }
        let member = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(contract::NO_AUTOMOD))?;
        Ok(defaults(member.kind))
    }

    /// Changes what `asked` sets of the rules (manage_workspace): the
    /// rules now, and whether they changed.
    ///
    /// # Errors
    /// `Invalid` for a malformed id, a word list past the limits or a
    /// new-member time out of range; `Forbidden` (`NO_AUTOMOD`) without
    /// manage_workspace; `Unavailable` when a module fails.
    pub async fn update_automod(
        &self,
        principal: Uuid,
        asked: &contract::UpdateAutomod,
    ) -> Result<(AutomodRules, bool), Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        if !self
            .may(principal, workspace, Capability::ManageWorkspace)
            .await
        {
            return Err(Error::Forbidden(contract::NO_AUTOMOD));
        }
        let words = if asked.set_words {
            Some(contract::checked_words(&asked.words).map_err(|why| Error::Invalid(why.into()))?)
        } else {
            None
        };
        if let Some(m) = asked.new_member_minutes
            && !(1..=contract::NEW_MEMBER_MINUTES_MAX).contains(&m)
        {
            return Err(Error::Invalid(contract::BAD_NEW_MEMBER_MINUTES.into()));
        }
        let before = self.rules_of(workspace, principal).await?;
        let after = AutomodRow {
            block_links: asked
                .block_links_from_new_members
                .unwrap_or(before.block_links),
            new_member_minutes: asked
                .new_member_minutes
                .map_or(before.new_member_minutes, |m| {
                    i32::try_from(m).unwrap_or(before.new_member_minutes)
                }),
            word_filter: asked.word_filter_enabled.unwrap_or(before.word_filter),
            words: words.unwrap_or_else(|| before.words.clone()),
        };
        if after == before && self.stored_rules(workspace).await?.is_some() {
            return Ok((to_contract(workspace, &after), false));
        }
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        Store::set_automod_in(&mut tx, workspace, &after, principal)
            .await
            .map_err(unavailable)?;
        let entry = super::audit_log::automod_updated(workspace, principal, &before, &after);
        if entry.changes_anything() {
            entry.write(&mut tx).await?;
        }
        tx.commit().await.map_err(unavailable)?;
        self.automod.0.invalidate(&workspace);
        tracing::info!(%workspace, by = %principal, "automod updated");
        Ok((to_contract(workspace, &after), after != before))
    }
}

#[cfg(test)]
#[path = "automod_tests.rs"]
mod tests;
