//! Group DMs (slice 9.2; docs/02 §9.29): adding people, naming the group
//! and leaving it. Opening one is [`Workspaces::open_dm`] with more than
//! one person ([`super::dms`]).
//!
//! - **Who:** anyone in the group; people added must share a workspace
//!   with whoever adds them, as for opening one. A group the caller isn't
//!   in gets `NO_SUCH_DM`, so ids can't be probed; a 1:1 DM can't be
//!   named, added to or left (`NOT_A_GROUP`).
//! - **One transaction** each: conversation's rows and the participant
//!   relationships in the authz outbox (the group as the aggregate). A
//!   leaver's relationship is deleted when the transaction commits, and
//!   the place cache forgets the group, so they stop reading and hearing
//!   it at once. Those added read it once the relay has written theirs.
//! - **Told:** everyone in the group afterwards hears `dm_updated` with
//!   the group as they see it; the leaver's other sessions hear `dm_left`.

use kizuna_contract_conversation::group_dms::{
    self as contract, GROUP_DM_PEOPLE_MAX, NO_SUCH_DM, NOBODY_TO_ADD, NOT_A_GROUP, TOO_MANY_PEOPLE,
};
use kizuna_contract_conversation::{self as conv};
use kizuna_module_access::{Change, outbox};
use kizuna_module_conversation::{Added, Conversation, Dm};
use sqlx::PgConnection;
use uuid::Uuid;

use super::messages::bytes;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// A group as each of its people now see it (the caller included, for
/// their other sessions); none when nothing changed.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupChange {
    /// The caller's answer.
    pub value: conv::Dm,
    pub told: Vec<(Uuid, conv::Dm)>,
}

/// A leave: whether the caller was in the group, and the group as each
/// of those left see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Left {
    pub left: bool,
    pub told: Vec<(Uuid, conv::Dm)>,
}

/// `raw` as the group `principal` is in, read in `conn`.
async fn group_of(conn: &mut PgConnection, principal: Uuid, raw: &[u8]) -> Result<Dm, Error> {
    let channel = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
    let dm = Conversation::dm_in(conn, channel, principal)
        .await
        .map_err(unavailable)?
        .ok_or_else(|| Error::NotFound(NO_SUCH_DM.into()))?;
    if !dm.group {
        return Err(Error::Invalid(NOT_A_GROUP.into()));
    }
    Ok(dm)
}

/// `seen` (as `viewer` sees it) for each of `people`: everyone in it but
/// them.
fn for_each(viewer: Uuid, seen: &conv::Dm) -> Vec<(Uuid, conv::Dm)> {
    let mut everyone: Vec<Vec<u8>> = seen.participant_ids.clone();
    everyone.push(bytes(viewer));
    everyone
        .iter()
        .filter_map(|raw| {
            let person = Uuid::from_slice(raw).ok()?;
            let mut theirs = seen.clone();
            theirs.participant_ids = everyone.iter().filter(|p| *p != raw).cloned().collect();
            Some((person, theirs))
        })
        .collect()
}

impl Workspaces {
    /// Group `channel` as `viewer` sees it now, and as everyone in it does.
    async fn group_now(
        &self,
        viewer: Uuid,
        channel: Uuid,
    ) -> Result<Option<(conv::Dm, Vec<(Uuid, conv::Dm)>)>, Error> {
        let mut conn = self.pool.acquire().await.map_err(unavailable)?;
        let dm = Conversation::dm_in(&mut conn, channel, viewer)
            .await
            .map_err(unavailable)?;
        drop(conn);
        let Some(dm) = dm else {
            return Ok(None);
        };
        let seen = self.dm_as_seen(dm).await?;
        let told = for_each(viewer, &seen);
        Ok(Some((seen, told)))
    }

    /// Adds `asked.principal_ids` to the group (those in it already are
    /// skipped).
    ///
    /// # Errors
    /// `NotFound` (`NO_SUCH_DM`) for a group the caller isn't in;
    /// `Invalid` for a 1:1 DM, nobody to add, past `GROUP_DM_PEOPLE_MAX`
    /// or a malformed id; `Forbidden` (`CANT_DM`) for someone who shares no
    /// workspace with the caller; `Unavailable` when a module fails.
    pub async fn add_to_group_dm(
        &self,
        principal: Uuid,
        asked: &contract::AddToGroupDm,
    ) -> Result<GroupChange, Error> {
        let people = self
            .people_to_message(principal, &asked.principal_ids, NOBODY_TO_ADD)
            .await?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let group = group_of(&mut tx, principal, &asked.channel_id).await?;
        let added =
            Conversation::add_to_group_in(&mut tx, group.channel, &people, GROUP_DM_PEOPLE_MAX)
                .await
                .map_err(unavailable)?;
        let Added::People { added, facts } = added else {
            return Err(Error::Invalid(TOO_MANY_PEOPLE.into()));
        };
        let pending = if added.is_empty() {
            None
        } else {
            let changes: Vec<Change> = facts.into_iter().map(Change::touch).collect();
            Some(
                outbox::record(&mut tx, group.channel, &changes)
                    .await
                    .map_err(unavailable)?,
            )
        };
        tx.commit().await.map_err(unavailable)?;
        if let Some(pending) = &pending {
            self.access.committed(pending);
            self.places.forget(group.channel);
            tracing::info!(channel = %group.channel, by = %principal, added = added.len(), "people added to a group DM");
        }
        let (value, told) = self
            .group_now(principal, group.channel)
            .await?
            .ok_or_else(|| Error::NotFound(NO_SUCH_DM.into()))?;
        let told = if added.is_empty() { Vec::new() } else { told };
        Ok(GroupChange { value, told })
    }

    /// Names the group (`asked.name` empty removes the name).
    ///
    /// # Errors
    /// `NotFound` (`NO_SUCH_DM`) for a group the caller isn't in;
    /// `Invalid` for a 1:1 DM, a name too long or a malformed id;
    /// `Unavailable` when a module fails.
    pub async fn rename_group_dm(
        &self,
        principal: Uuid,
        asked: &contract::RenameGroupDm,
    ) -> Result<GroupChange, Error> {
        let name = contract::group_name(&asked.name).map_err(|why| Error::Invalid(why.into()))?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let group = group_of(&mut tx, principal, &asked.channel_id).await?;
        let named = (!name.is_empty()).then_some(name.as_str());
        let changed = Conversation::rename_group_in(&mut tx, group.channel, named)
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        let (value, told) = self
            .group_now(principal, group.channel)
            .await?
            .ok_or_else(|| Error::NotFound(NO_SUCH_DM.into()))?;
        let told = if changed { told } else { Vec::new() };
        Ok(GroupChange { value, told })
    }

    /// `principal` leaves the group. Not in it (any more): nothing
    /// changes, the same answer.
    ///
    /// # Errors
    /// `Invalid` for a 1:1 DM or a malformed id; `Unavailable` when a
    /// module fails.
    pub async fn leave_group_dm(
        &self,
        principal: Uuid,
        asked: &contract::LeaveGroupDm,
    ) -> Result<Left, Error> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let group = match group_of(&mut tx, principal, &asked.channel_id).await {
            Ok(group) => group,
            Err(Error::NotFound(_)) => {
                return Ok(Left {
                    left: false,
                    told: Vec::new(),
                });
            }
            Err(e) => return Err(e),
        };
        let gone = Conversation::leave_group_in(&mut tx, group.channel, principal)
            .await
            .map_err(unavailable)?;
        let Some(fact) = gone else {
            return Ok(Left {
                left: false,
                told: Vec::new(),
            });
        };
        let pending = outbox::record(&mut tx, group.channel, &[Change::delete(fact)])
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        self.access.committed(&pending);
        self.places.forget(group.channel);
        tracing::info!(channel = %group.channel, who = %principal, "left a group DM");
        let told = match group.others.first() {
            Some(viewer) => self
                .group_now(*viewer, group.channel)
                .await?
                .map(|(_, told)| told)
                .unwrap_or_default(),
            None => Vec::new(),
        };
        Ok(Left { left: true, told })
    }
}

#[cfg(test)]
#[path = "group_dms_tests.rs"]
mod tests;
