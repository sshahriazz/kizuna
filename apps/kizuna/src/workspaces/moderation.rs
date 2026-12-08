//! Bans and timeouts (slice 10.4; `access.ban_member`,
//! `access.unban_member`, `access.timeout_member`, `access.end_timeout`,
//! `access.fetch_bans`).
//!
//! - **Who on whom:** `ban_members` / `timeout_members`, and the caller's
//!   most senior role above the other's (the owner may act on anyone
//!   else); never the owner, never oneself. A ban works on someone who
//!   isn't a member (any more) too; a timeout only on a member.
//! - **A ban, one transaction:** the membership ends (departure banned),
//!   the ban is recorded and their roles, grants and channel access there
//!   go ([`Store::ban_in`]), their joined and hidden channels go, the
//!   messages they wrote in the workspace's channels within the chosen
//!   window are deleted (at most [`contract::BAN_DELETES_MAX`], as a
//!   moderator's delete is, [`Workspaces::delete_in`]), and the
//!   relationships go to the authz outbox. The revocation holds in this
//!   node's decision cache at commit. Banned already: nothing changes.
//! - **A timeout** replaces one in force; it ends by itself (an expiring
//!   relationship), or early with `end_timeout`.
//! - **After the commit** the caller tells the person (their sessions drop
//!   the workspace on a ban), delivers the deletes, and tells whoever's
//!   permissions changed.

use kizuna_contract_access::moderation::{self as contract, Ban, Bans, Timeout};
use kizuna_contract_audit as audit;
use kizuna_contract_authz::Capability;
use kizuna_contract_directory::{self as directory, Departure};
use kizuna_module_access::{BanRow, Change, Store, TimeoutRow};
use kizuna_module_conversation::{Conversation, Place};
use kizuna_module_directory::Directory;
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::edits::MessageChanged;
use super::invites::workspace_id;
use super::messages::bytes;
use super::permissions::Affected;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// A ban's outcome, for the gateway.
#[derive(Debug, Clone, PartialEq)]
pub struct Banned {
    pub ban: Ban,
    /// They were a member: their departure, for their sessions.
    pub left: Option<directory::MemberLeft>,
    /// The messages it deleted, to deliver.
    pub deleted: Vec<MessageChanged>,
    /// Whose permissions changed; `None` when nothing did.
    pub affected: Option<Affected>,
}

/// A timeout's outcome (or an unban's: `affected` only).
#[derive(Debug, Clone, PartialEq)]
pub struct Sanctioned<T> {
    pub value: T,
    pub changed: bool,
    pub affected: Option<Affected>,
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

/// A reason as kept: trimmed; `None` when empty.
fn reason_of(raw: &str) -> Result<Option<String>, Error> {
    let r = raw.trim();
    if r.chars().count() > contract::REASON_MAX {
        return Err(Error::Invalid(contract::REASON_TOO_LONG.into()));
    }
    Ok((!r.is_empty()).then(|| r.to_owned()))
}

fn ban_of(workspace: Uuid, r: &BanRow) -> Ban {
    Ban {
        workspace_id: bytes(workspace),
        principal_id: bytes(r.principal),
        reason: r.reason.clone().unwrap_or_default(),
        banned_by: bytes(r.banned_by),
        banned_at_ms: r.banned_at_ms,
        ..Ban::default()
    }
}

fn timeout_of(workspace: Uuid, r: &TimeoutRow) -> Timeout {
    Timeout {
        workspace_id: bytes(workspace),
        principal_id: bytes(r.principal),
        until_ms: r.until_ms,
        reason: r.reason.clone().unwrap_or_default(),
        set_by: bytes(r.set_by),
    }
}

impl Workspaces {
    /// Whether `principal` may use `capability` on `target` in
    /// `workspace`: a member with it, above them (the owner over anyone
    /// else), never on the owner or themselves.
    ///
    /// # Errors
    /// `Forbidden` (`refusal` or `SANCTION_ABOVE`); `Unavailable` when a
    /// module fails.
    pub(super) async fn may_sanction(
        &self,
        principal: Uuid,
        (workspace, target): (Uuid, Uuid),
        capability: Capability,
        refusal: &'static str,
    ) -> Result<(), Error> {
        let view = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(refusal))?;
        if !self.may(principal, workspace, capability).await {
            return Err(Error::Forbidden(refusal));
        }
        if target == principal || target == view.owner_id {
            return Err(Error::Forbidden(contract::SANCTION_ABOVE));
        }
        if view.owner_id != principal {
            let store = self.access.store();
            let (mine, theirs) = tokio::try_join!(
                store.highest_position(workspace, principal),
                store.highest_position(workspace, target),
            )
            .map_err(unavailable)?;
            if mine <= theirs {
                return Err(Error::Forbidden(contract::SANCTION_ABOVE));
            }
        }
        Ok(())
    }

    /// Bans the asked person, deleting their recent messages as asked.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or a long reason; `Forbidden` as
    /// [`Workspaces::may_sanction`]; `Unavailable` when a module fails.
    pub async fn ban_member(
        &self,
        principal: Uuid,
        asked: &contract::BanMember,
    ) -> Result<Banned, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let target =
            Uuid::from_slice(&asked.principal_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let reason = reason_of(&asked.reason)?;
        self.may_sanction(
            principal,
            (workspace, target),
            Capability::BanMembers,
            contract::NO_BAN,
        )
        .await?;
        // Their messages in the window, in this workspace's channels.
        let doomed: Vec<(Uuid, Uuid)> = match contract::delete_window_ms(asked.delete_messages()) {
            None => Vec::new(),
            Some(window) => {
                let limit = i64::try_from(contract::BAN_DELETES_MAX).unwrap_or(1_000);
                let written = self
                    .messaging
                    .written_since(target, now_ms() - window, limit)
                    .await
                    .map_err(unavailable)?;
                let mut channels: Vec<Uuid> = written.iter().map(|(c, _)| *c).collect();
                channels.sort_unstable();
                channels.dedup();
                let places = self.places(&channels).await?;
                written
                    .into_iter()
                    .filter(|(c, _)| places.get(c) == Some(&Place::Workspace(workspace)))
                    .collect()
            }
        };
        let label = self.person_label(target).await;
        let mut ban = Ban {
            workspace_id: bytes(workspace),
            principal_id: bytes(target),
            reason: reason.clone().unwrap_or_default(),
            banned_by: bytes(principal),
            banned_at_ms: now_ms(),
            ..Ban::default()
        };

        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let gone = Directory::leave_in(&mut tx, workspace, target, Departure::Banned)
            .await
            .map_err(unavailable)?;
        let Some(banned) = Store::ban_in(&mut tx, workspace, target, reason.as_deref(), principal)
            .await
            .map_err(unavailable)?
        else {
            // Banned already (and so not a member): nothing to do.
            drop(tx);
            return Ok(Banned {
                ban,
                left: None,
                deleted: Vec::new(),
                affected: None,
            });
        };
        let mut changes: Vec<Change> = Vec::new();
        if let Some(gone) = &gone {
            changes.extend(gone.facts.iter().cloned().map(Change::delete));
            Conversation::forget_member_in(&mut tx, workspace, target)
                .await
                .map_err(unavailable)?;
        }
        changes.extend(banned);
        let place = Place::Workspace(workspace);
        let mut deleted = Vec::with_capacity(doomed.len());
        let mut files = Vec::new();
        for at in doomed {
            if let Some((changed, f)) = Self::delete_in(&mut tx, &place, at).await? {
                deleted.push(changed);
                files.extend(f);
            }
        }
        let window = match asked.delete_messages() {
            contract::DeleteWindow::None => "none",
            contract::DeleteWindow::Hour => "hour",
            contract::DeleteWindow::Day => "day",
            contract::DeleteWindow::Week => "week",
        };
        let entry = Logged::new(workspace, principal, audit::MEMBER_BANNED)
            .on(audit_log::PERSON, target, label)
            .set("delete_messages", "", window)
            .set("messages_deleted", "", deleted.len().to_string())
            .because(reason.as_deref().unwrap_or_default());
        self.commit_logged(tx, workspace, &changes, Some(&entry))
            .await?;
        if !deleted.is_empty() {
            self.relay.committed();
        }
        self.drop_files(&files).await;
        tracing::info!(%workspace, member = %target, by = %principal, deleted = deleted.len(), "a person was banned");
        ban.deleted_messages = u32::try_from(deleted.len()).unwrap_or(u32::MAX);
        Ok(Banned {
            ban,
            left: gone.map(|g| directory::MemberLeft {
                workspace_id: bytes(workspace),
                principal_id: bytes(target),
                departure: Departure::Banned.into(),
                reason: reason.unwrap_or_default(),
                member_count: g.member_count,
            }),
            deleted,
            affected: Some(Affected::one(workspace, target)),
        })
    }

    /// Lifts the asked person's ban (they may join again by invite; what
    /// it deleted stays deleted).
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`NO_BAN`) without
    /// ban_members; `Unavailable` when a module fails.
    pub async fn unban_member(
        &self,
        principal: Uuid,
        asked: &contract::UnbanMember,
    ) -> Result<Sanctioned<Ban>, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let target =
            Uuid::from_slice(&asked.principal_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        if !self.may(principal, workspace, Capability::BanMembers).await {
            return Err(Error::Forbidden(contract::NO_BAN));
        }
        let label = self.person_label(target).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let Some((row, change)) = Store::lift_ban_in(&mut tx, workspace, target, principal)
            .await
            .map_err(unavailable)?
        else {
            return Ok(Sanctioned {
                value: Ban {
                    workspace_id: bytes(workspace),
                    principal_id: bytes(target),
                    ..Ban::default()
                },
                changed: false,
                affected: None,
            });
        };
        let entry = Logged::new(workspace, principal, audit::MEMBER_UNBANNED).on(
            audit_log::PERSON,
            target,
            label,
        );
        self.commit_logged(tx, workspace, &[change], Some(&entry))
            .await?;
        tracing::info!(%workspace, member = %target, by = %principal, "a ban was lifted");
        let mut value = ban_of(workspace, &row);
        value.lifted_at_ms = now_ms();
        Ok(Sanctioned {
            value,
            changed: true,
            affected: Some(Affected::one(workspace, target)),
        })
    }

    /// Times the asked member out for the asked duration (replacing a
    /// timeout in force).
    ///
    /// # Errors
    /// `Invalid` for a malformed id, a long reason or no duration;
    /// `Forbidden` as [`Workspaces::may_sanction`], or for someone not a
    /// member (`NOT_A_MEMBER`); `Unavailable` when a module fails.
    pub async fn timeout_member(
        &self,
        principal: Uuid,
        asked: &contract::TimeoutMember,
    ) -> Result<Sanctioned<Timeout>, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let target =
            Uuid::from_slice(&asked.principal_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let reason = reason_of(&asked.reason)?;
        let length =
            contract::timeout_ms(asked.duration()).map_err(|why| Error::Invalid(why.into()))?;
        self.may_sanction(
            principal,
            (workspace, target),
            Capability::TimeoutMembers,
            contract::NO_TIMEOUT,
        )
        .await?;
        if self
            .directory
            .membership(workspace, target)
            .await
            .map_err(unavailable)?
            .is_none()
        {
            return Err(Error::Forbidden(directory::NOT_A_MEMBER));
        }
        let until_ms = now_ms() + length;
        let label = self.person_label(target).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let change = Store::time_out_in(
            &mut tx,
            workspace,
            target,
            until_ms,
            reason.as_deref(),
            principal,
        )
        .await
        .map_err(unavailable)?;
        let entry = Logged::new(workspace, principal, audit::MEMBER_TIMED_OUT)
            .on(audit_log::PERSON, target, label)
            .set("until", "", audit_log::ms(Some(until_ms)))
            .because(reason.as_deref().unwrap_or_default());
        self.commit_logged(tx, workspace, &[change], Some(&entry))
            .await?;
        tracing::info!(%workspace, member = %target, by = %principal, until_ms, "a member was timed out");
        Ok(Sanctioned {
            value: Timeout {
                workspace_id: bytes(workspace),
                principal_id: bytes(target),
                until_ms,
                reason: reason.unwrap_or_default(),
                set_by: bytes(principal),
            },
            changed: true,
            affected: Some(Affected::one(workspace, target)),
        })
    }

    /// Ends the asked member's timeout now.
    ///
    /// # Errors
    /// As [`Workspaces::timeout_member`].
    pub async fn end_timeout(
        &self,
        principal: Uuid,
        asked: &contract::EndTimeout,
    ) -> Result<Sanctioned<Timeout>, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let target =
            Uuid::from_slice(&asked.principal_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        self.may_sanction(
            principal,
            (workspace, target),
            Capability::TimeoutMembers,
            contract::NO_TIMEOUT,
        )
        .await?;
        let value = Timeout {
            workspace_id: bytes(workspace),
            principal_id: bytes(target),
            set_by: bytes(principal),
            ..Timeout::default()
        };
        // When it would have ended, for the log (read just before).
        let was = self
            .access
            .store()
            .timeouts(workspace)
            .await
            .map_err(unavailable)?
            .into_iter()
            .find(|t| t.principal == target)
            .map(|t| t.until_ms);
        let label = self.person_label(target).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let Some(change) = Store::end_time_out_in(&mut tx, workspace, target)
            .await
            .map_err(unavailable)?
        else {
            return Ok(Sanctioned {
                value,
                changed: false,
                affected: None,
            });
        };
        let entry = Logged::new(workspace, principal, audit::TIMEOUT_ENDED)
            .on(audit_log::PERSON, target, label)
            .set("until", audit_log::ms(was), audit_log::ms(Some(now_ms())));
        self.commit_logged(tx, workspace, &[change], Some(&entry))
            .await?;
        tracing::info!(%workspace, member = %target, by = %principal, "a timeout was ended");
        Ok(Sanctioned {
            value,
            changed: true,
            affected: Some(Affected::one(workspace, target)),
        })
    }

    /// A page of the bans in force (newest first, with who they are) and
    /// every timeout in force, for those with ban_members.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or half a cursor; `Forbidden`
    /// (`NO_BAN`); `Unavailable` when a module fails.
    pub async fn fetch_bans(
        &self,
        principal: Uuid,
        asked: &contract::FetchBans,
    ) -> Result<Bans, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        if !self.may(principal, workspace, Capability::BanMembers).await {
            return Err(Error::Forbidden(contract::NO_BAN));
        }
        let before = match (asked.before_ms, asked.before_id.is_empty()) {
            (0, true) => None,
            (ms, false) if ms != 0 => Some((
                ms,
                Uuid::from_slice(&asked.before_id).map_err(|_| Error::Invalid(MALFORMED.into()))?,
            )),
            _ => return Err(Error::Invalid(contract::BAD_CURSOR.into())),
        };
        let limit = match asked.limit {
            0 => 50,
            n => n.min(100),
        };
        let store = self.access.store();
        let ((mut rows, total), timeouts) = tokio::try_join!(
            store.bans(workspace, before, i64::from(limit) + 1),
            store.timeouts(workspace),
        )
        .map_err(unavailable)?;
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        let ids: Vec<Uuid> = rows.iter().map(|r| r.principal).collect();
        let profiles = self
            .identity
            .store()
            .profiles(&ids)
            .await
            .map_err(unavailable)?;
        let bans = rows
            .iter()
            .map(|r| {
                let mut ban = ban_of(workspace, r);
                if let Some(p) = profiles
                    .iter()
                    .find(|p| p.principal_id == r.principal.as_bytes())
                {
                    ban.username.clone_from(&p.username);
                    ban.display_name.clone_from(&p.display_name);
                }
                ban
            })
            .collect();
        Ok(Bans {
            bans,
            more,
            total: u32::try_from(total).unwrap_or(u32::MAX),
            timeouts: timeouts.iter().map(|t| timeout_of(workspace, t)).collect(),
        })
    }
}

#[cfg(test)]
#[path = "moderation_tests.rs"]
pub(super) mod tests;
