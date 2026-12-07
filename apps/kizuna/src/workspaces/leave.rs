//! Leaving and kicks (slice 4.5; `directory.leave_workspace`,
//! `directory.kick_member`).
//!
//! - **Leaving:** any member but the owner (who transfers ownership first,
//!   4.6).
//! - **Kicking:** needs `kick_members`, and the kicker's most senior role
//!   must be above the other's (the owner may kick anyone). Nobody kicks
//!   the owner, or themselves.
//! - **One transaction:** directory marks the membership left or kicked and
//!   counts one fewer; access forgets the person's roles, grants and
//!   channel access there; conversation drops their joined channels,
//!   hidden channels and followed threads there (5.2, 9.3: a thread of a
//!   workspace channel is the workspace's); their relationships go to the
//!   authz outbox with it. Someone already gone changes nothing (asking again is safe).
//! - The person stops hearing the workspace at once: delivery checks who
//!   may see a channel on every message (docs/02 §9.1); the gateway tells
//!   their sessions so the rail drops it.

use kizuna_contract_authz::Capability;
use kizuna_contract_directory::{self as contract, Departure};
use kizuna_module_access::{Change, Question, Store};
use kizuna_module_directory::Directory;
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::invites::workspace_id;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// The answer to a leave or a kick, and whether anything changed (only
/// then is anyone told).
#[derive(Debug, Clone, PartialEq)]
pub struct Departed {
    pub left: contract::MemberLeft,
    pub changed: bool,
}

impl Workspaces {
    /// `principal` leaves the asked workspace.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`OWNER_STAYS`) for the
    /// owner; `Unavailable` when a module fails.
    pub async fn leave(
        &self,
        principal: Uuid,
        asked: &contract::LeaveWorkspace,
    ) -> Result<Departed, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let view = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?;
        match view {
            Some(w) if w.owner_id == principal => Err(Error::Forbidden(contract::OWNER_STAYS)),
            Some(_) => {
                self.depart(workspace, principal, Departure::Left, String::new(), None)
                    .await
            }
            None => Ok(unchanged(workspace, principal, Departure::Left)),
        }
    }

    /// `principal` kicks the asked member out.
    ///
    /// # Errors
    /// `Invalid` for a malformed id, a reason that's too long, or kicking
    /// oneself; `Forbidden` for someone not a member (`NOT_A_MEMBER`),
    /// without kick_members (`NO_KICK`), for the owner (`OWNER_NOT_KICKED`)
    /// or someone as senior (`KICK_ABOVE`); `Unavailable` when a module
    /// fails.
    pub async fn kick(
        &self,
        principal: Uuid,
        asked: &contract::KickMember,
    ) -> Result<Departed, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let target =
            Uuid::from_slice(&asked.principal_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let reason = asked.reason.trim();
        if reason.chars().count() > contract::REASON_MAX {
            return Err(Error::Invalid(contract::REASON_TOO_LONG.into()));
        }
        if target == principal {
            return Err(Error::Invalid(contract::KICK_YOURSELF.into()));
        }
        let view = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(contract::NOT_A_MEMBER))?;
        let allowed = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Workspace {
                    workspace,
                    capability: Capability::KickMembers,
                },
            )
            .await;
        if !allowed {
            return Err(Error::Forbidden(contract::NO_KICK));
        }
        if view.owner_id == target {
            return Err(Error::Forbidden(contract::OWNER_NOT_KICKED));
        }
        if view.owner_id != principal {
            let store = self.access.store();
            let (mine, theirs) = tokio::try_join!(
                store.highest_position(workspace, principal),
                store.highest_position(workspace, target),
            )
            .map_err(unavailable)?;
            if mine <= theirs {
                return Err(Error::Forbidden(contract::KICK_ABOVE));
            }
        }
        // In the workspace's log (10.5), with the kick.
        let entry = Logged::new(workspace, principal, kizuna_contract_audit::MEMBER_KICKED)
            .on(audit_log::PERSON, target, self.person_label(target).await)
            .because(reason);
        self.depart(
            workspace,
            target,
            Departure::Kicked,
            reason.to_owned(),
            Some(entry),
        )
        .await
    }

    /// `who` stops being a member, as `how` says, with everything access
    /// held for them there and `entry` in the audit log; one transaction.
    async fn depart(
        &self,
        workspace: Uuid,
        who: Uuid,
        how: Departure,
        reason: String,
        entry: Option<Logged>,
    ) -> Result<Departed, Error> {
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let Some(gone) = Directory::leave_in(&mut tx, workspace, who, how)
            .await
            .map_err(unavailable)?
        else {
            tx.commit().await.map_err(unavailable)?;
            return Ok(unchanged(workspace, who, how));
        };
        let mut changes: Vec<Change> = gone.facts.into_iter().map(Change::delete).collect();
        changes.extend(
            Store::forget_member_in(&mut tx, workspace, who)
                .await
                .map_err(unavailable)?,
        );
        // Their joined and hidden channels go with them (5.2).
        kizuna_module_conversation::Conversation::forget_member_in(&mut tx, workspace, who)
            .await
            .map_err(unavailable)?;
        self.commit_logged(tx, workspace, &changes, entry.as_ref())
            .await?;
        tracing::info!(%workspace, member = %who, departure = how.as_str_name(), "a member went");
        Ok(Departed {
            left: contract::MemberLeft {
                workspace_id: workspace.as_bytes().to_vec(),
                principal_id: who.as_bytes().to_vec(),
                departure: how.into(),
                reason,
                member_count: gone.member_count,
            },
            changed: true,
        })
    }
}

/// The answer for someone who was already gone: nothing changed, nobody
/// told, no count.
fn unchanged(workspace: Uuid, who: Uuid, how: Departure) -> Departed {
    Departed {
        left: contract::MemberLeft {
            workspace_id: workspace.as_bytes().to_vec(),
            principal_id: who.as_bytes().to_vec(),
            departure: how.into(),
            reason: String::new(),
            member_count: 0,
        },
        changed: false,
    }
}

#[cfg(test)]
#[path = "leave_tests.rs"]
mod leave_tests;
