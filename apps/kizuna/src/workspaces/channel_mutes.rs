//! Mutes (slice 10.2; docs/03 §5.3): someone may still see and read one
//! channel, but not post or react there, for an hour, a day or a week
//! (`access.mute_member` / `access.unmute_member`). A mute is a row of
//! `access.channel_mutes` and an expiring `muted` relationship, so it ends
//! on its own with nothing to clean up.
//!
//! - Needs `mute` in the channel (its managers, or those who see it and
//!   may time members out).
//! - The order applies (docs/03 §5.3): only someone whose most senior role
//!   is below the caller's; never the owner or oneself (the owner may mute
//!   anyone else).
//! - Muting takes away at once (before SpiceDB has it); unmuting counts
//!   once the relay has it. Not muted: an unmute changes nothing.

use kizuna_contract_access::{self as contract, channel_access as editor};
use kizuna_contract_audit as audit;
use kizuna_contract_authz::ChannelPermission;
use kizuna_module_access::{MuteRow, Store};
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::{Affected, Error, MALFORMED, Workspaces, unavailable};

/// A mute set or ended, and who to tell.
#[derive(Debug, Clone, PartialEq)]
pub struct MuteChange {
    pub value: editor::ChannelMute,
    /// The person muted or unmuted.
    pub person: Uuid,
    pub changed: bool,
    /// The person, when it changed anything (10.3).
    pub affected: Option<Affected>,
}

pub(super) fn to_contract_mute(workspace: Uuid, channel: Uuid, m: MuteRow) -> editor::ChannelMute {
    editor::ChannelMute {
        workspace_id: workspace.as_bytes().to_vec(),
        channel_id: channel.as_bytes().to_vec(),
        principal_id: m.principal.as_bytes().to_vec(),
        until_ms: m.until_ms,
        reason: m.reason.unwrap_or_default(),
        set_by: m.set_by.as_bytes().to_vec(),
    }
}

impl Workspaces {
    /// The channel and the person a mute names, when `principal` may mute
    /// them there.
    async fn mutable(
        &self,
        principal: Uuid,
        channel: &[u8],
        person: &[u8],
    ) -> Result<(Uuid, Uuid, Uuid, String), Error> {
        let person = Uuid::from_slice(person).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let (c, w, d) = self.visible_channel(principal, channel).await?;
        if !d.allows(ChannelPermission::Mute) {
            return Err(Error::Forbidden(editor::NO_MUTE));
        }
        if self
            .directory
            .members_among(w.id, &[person])
            .await
            .map_err(unavailable)?
            .is_empty()
        {
            return Err(Error::Invalid(contract::NOT_THEIR_WORKSPACE.into()));
        }
        if person == principal || person == w.owner_id {
            return Err(Error::Forbidden(editor::MUTE_ABOVE));
        }
        if w.owner_id != principal {
            let store = self.access.store();
            let (mine, theirs) = tokio::try_join!(
                store.highest_position(w.id, principal),
                store.highest_position(w.id, person),
            )
            .map_err(unavailable)?;
            if mine <= theirs {
                return Err(Error::Forbidden(editor::MUTE_ABOVE));
            }
        }
        Ok((w.id, c.id, person, c.name))
    }

    /// Mutes someone in a channel for an hour, a day or a week (replacing
    /// a mute in force).
    ///
    /// # Errors
    /// `NotFound` for a channel the caller can't see; `Forbidden` without
    /// mute there or for someone not below the caller; `Invalid` for a bad
    /// duration, a long reason, someone not a member or a malformed id;
    /// `Unavailable` when a module fails.
    pub async fn mute_member(
        &self,
        principal: Uuid,
        asked: &editor::MuteMember,
    ) -> Result<MuteChange, Error> {
        let span = editor::mute_ms(asked.duration()).map_err(|why| Error::Invalid(why.into()))?;
        let reason = asked.reason.trim();
        if reason.chars().count() > editor::REASON_MAX {
            return Err(Error::Invalid(editor::REASON_TOO_LONG.into()));
        }
        let (ws, channel, person, name) = self
            .mutable(principal, &asked.channel_id, &asked.principal_id)
            .await?;
        let until = super::files::now_ms() + span;
        let why = (!reason.is_empty()).then_some(reason);
        let label = self.person_label(person).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let changes = Store::mute_in(&mut tx, (ws, channel), person, until, why, principal)
            .await
            .map_err(super::roles::store_error)?;
        let entry = Logged::new(ws, principal, audit::MEMBER_MUTED)
            .on(audit_log::PERSON, person, label)
            .set("channel", "", name)
            .set("until", "", audit_log::ms(Some(until)))
            .because(reason);
        self.commit_logged(tx, ws, &changes, Some(&entry)).await?;
        tracing::info!(%channel, member = %person, by = %principal, "member muted");
        Ok(MuteChange {
            value: to_contract_mute(
                ws,
                channel,
                MuteRow {
                    principal: person,
                    until_ms: until,
                    reason: why.map(str::to_owned),
                    set_by: principal,
                },
            ),
            person,
            changed: true,
            affected: Some(Affected::one(ws, person)),
        })
    }

    /// Ends someone's mute in a channel now.
    ///
    /// # Errors
    /// As [`Workspaces::mute_member`].
    pub async fn unmute_member(
        &self,
        principal: Uuid,
        asked: &editor::UnmuteMember,
    ) -> Result<MuteChange, Error> {
        let (ws, channel, person, name) = self
            .mutable(principal, &asked.channel_id, &asked.principal_id)
            .await?;
        let label = self.person_label(person).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let changes = Store::unmute_in(&mut tx, channel, person)
            .await
            .map_err(unavailable)?;
        let changed = !changes.is_empty();
        let entry = changed.then(|| {
            Logged::new(ws, principal, audit::MEMBER_UNMUTED)
                .on(audit_log::PERSON, person, label)
                .set("channel", name, "")
        });
        self.commit_logged(tx, ws, &changes, entry.as_ref()).await?;
        if changed {
            tracing::info!(%channel, member = %person, by = %principal, "member unmuted");
        }
        Ok(MuteChange {
            value: editor::ChannelMute {
                workspace_id: ws.as_bytes().to_vec(),
                channel_id: channel.as_bytes().to_vec(),
                principal_id: person.as_bytes().to_vec(),
                set_by: principal.as_bytes().to_vec(),
                ..editor::ChannelMute::default()
            },
            person,
            changed,
            affected: changed.then(|| Affected::one(ws, person)),
        })
    }
}

#[cfg(test)]
#[path = "channel_mutes_tests.rs"]
mod tests;
