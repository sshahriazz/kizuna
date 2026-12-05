//! Invites in the running server (slice 4.2): the app joins directory
//! (invites, memberships), access (who may manage invites, bans, the authz
//! outbox) and identity (the inviter's name).
//!
//! - Creating, listing and revoking need `manage_invites` in the workspace,
//!   checked through the decision cache (fail closed: SpiceDB down and
//!   nothing cached means no).
//! - Accepting needs a signed-in person who isn't banned there. The
//!   membership, the invite's use, the member count and the member
//!   relationship commit in one transaction; then the relay tells SpiceDB.
//! - A new member is announced: "joined" in #general, a system message
//!   written in the same transaction (slice 6.1; [`Joined::posted`]).
//!   Joining again writes nothing.
//! - A new invite's defaults follow the workspace's kind (owner decision
//!   2026-12-05): `kizuna_contract_directory::invites::defaults`, which the
//!   apps' forms start from; any offered choice is accepted here.

use std::collections::HashMap;

use kizuna_contract_authz::Capability;
use kizuna_contract_directory as contract;
use kizuna_contract_directory::invites::{
    self as codes, EXPIRY_CHOICES, InvitePreview, MAX_USES_CHOICES,
};
use kizuna_module_access::{Change, Question, Store, outbox};
use kizuna_module_directory::{AcceptError, Directory, NewInvite};
use uuid::Uuid;

use super::messages::{Posted, published};
use super::{Error, MALFORMED, Workspaces, to_contract, unavailable};

/// An accepted invite.
#[derive(Debug, Clone, PartialEq)]
pub struct Joined {
    pub workspace: contract::Workspace,
    /// Whether they weren't in already.
    pub joined: bool,
    /// The "joined" message in #general, committed; the caller fans it
    /// out. `None` when they were in already, or it couldn't be sealed.
    pub posted: Option<Posted>,
}

pub(super) fn workspace_id(bytes: &[u8]) -> Result<Uuid, Error> {
    Uuid::from_slice(bytes).map_err(|_| Error::Invalid(MALFORMED.into()))
}

fn canonical(code: &str) -> Result<String, Error> {
    match codes::parse(code) {
        codes::Parsed::Code(c) => Ok(c),
        codes::Parsed::Incomplete(why) | codes::Parsed::Wrong(why) => {
            Err(Error::Invalid(why.to_owned()))
        }
    }
}

fn to_contract_invite(
    i: kizuna_module_directory::Invite,
    names: &HashMap<Uuid, String>,
) -> contract::Invite {
    contract::Invite {
        created_by_name: names.get(&i.created_by).cloned().unwrap_or_default(),
        code: i.code,
        workspace_id: i.workspace_id.as_bytes().to_vec(),
        created_by: i.created_by.as_bytes().to_vec(),
        uses: u32::try_from(i.uses).unwrap_or(0),
        max_uses: i.max_uses.and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
        expires_at_ms: i.expires_at_ms.unwrap_or(0),
        created_at_ms: i.created_at_ms,
        revoked_at_ms: i.revoked_at_ms.unwrap_or(0),
    }
}

impl Workspaces {
    /// Refuses unless `principal` may manage invites in `workspace`.
    async fn manages_invites(&self, principal: Uuid, workspace: Uuid) -> Result<(), Error> {
        let allowed = self
            .access
            .authorizer()
            .check(
                principal,
                Question::Workspace {
                    workspace,
                    capability: Capability::ManageInvites,
                },
            )
            .await;
        if allowed {
            Ok(())
        } else {
            Err(Error::Forbidden(contract::NO_INVITES))
        }
    }

    /// Display names of `ids` (missing ones are left out).
    async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, Error> {
        let mut names = HashMap::new();
        for &id in ids {
            if names.contains_key(&id) {
                continue;
            }
            if let Some(p) = self
                .identity
                .store()
                .principal(id)
                .await
                .map_err(unavailable)?
            {
                names.insert(id, p.display_name);
            }
        }
        Ok(names)
    }

    /// A new invite link to `workspace`, made by `principal`.
    ///
    /// # Errors
    /// `Forbidden` without manage_invites; `Invalid` for a choice the menus
    /// don't offer; `Unavailable` when a module fails.
    pub async fn create_invite(
        &self,
        principal: Uuid,
        workspace: &[u8],
        expires_in_s: u32,
        max_uses: u32,
    ) -> Result<contract::Invite, Error> {
        let workspace = workspace_id(workspace)?;
        if !EXPIRY_CHOICES.contains(&expires_in_s) || !MAX_USES_CHOICES.contains(&max_uses) {
            return Err(Error::Invalid(
                "Choose how long the invite lasts and how many can use it from the lists.".into(),
            ));
        }
        self.manages_invites(principal, workspace).await?;
        for _ in 0..3 {
            let random = Uuid::new_v4();
            let mut bytes = [0u8; 8];
            bytes.copy_from_slice(&random.as_bytes()[..8]);
            let code = codes::code_from(bytes);
            let made = self
                .directory
                .create_invite(&NewInvite {
                    code: &code,
                    workspace,
                    by: principal,
                    expires_in_s: (expires_in_s > 0).then_some(expires_in_s),
                    max_uses: (max_uses > 0).then_some(max_uses),
                })
                .await
                .map_err(unavailable)?;
            if let Some(made) = made {
                tracing::info!(%workspace, by = %principal, "invite created");
                let names = self.names(&[principal]).await?;
                return Ok(to_contract_invite(made, &names));
            }
        }
        Err(Error::Unavailable(
            "three invite codes in a row were taken".into(),
        ))
    }

    /// The invites of `workspace` that still work, newest first.
    ///
    /// # Errors
    /// `Forbidden` without manage_invites; `Unavailable` when a module fails.
    pub async fn invites(
        &self,
        principal: Uuid,
        workspace: &[u8],
    ) -> Result<contract::Invites, Error> {
        let workspace = workspace_id(workspace)?;
        self.manages_invites(principal, workspace).await?;
        let live = self
            .directory
            .live_invites(workspace)
            .await
            .map_err(unavailable)?;
        let by: Vec<Uuid> = live.iter().map(|i| i.created_by).collect();
        let names = self.names(&by).await?;
        Ok(contract::Invites {
            invites: live
                .into_iter()
                .map(|i| to_contract_invite(i, &names))
                .collect(),
        })
    }

    /// Stops invite `code` of `workspace`.
    ///
    /// # Errors
    /// `Forbidden` without manage_invites; `NotFound` for another
    /// workspace's or no invite; `Unavailable` when a module fails.
    pub async fn revoke_invite(
        &self,
        principal: Uuid,
        workspace: &[u8],
        code: &str,
    ) -> Result<contract::Invite, Error> {
        let workspace = workspace_id(workspace)?;
        let code = canonical(code)?;
        self.manages_invites(principal, workspace).await?;
        let revoked = self
            .directory
            .revoke_invite(workspace, &code)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(codes::UNKNOWN.into()))?;
        tracing::info!(%workspace, by = %principal, "invite revoked");
        let names = self.names(&[revoked.created_by]).await?;
        Ok(to_contract_invite(revoked, &names))
    }

    /// Joins `principal` to the workspace of invite `code`, with "joined"
    /// in its #general when they weren't in already.
    ///
    /// # Errors
    /// `NotFound` for no such invite; `Invalid` when it can't be used (why,
    /// and who to ask); `Forbidden` when banned there; `Unavailable` when a
    /// module fails.
    pub async fn accept_invite(&self, principal: Uuid, code: &str) -> Result<Joined, Error> {
        let code = canonical(code)?;
        // The key "joined" is sealed with, got before the transaction (so
        // OpenBao is never waited on with a connection held), and only for
        // someone not in already.
        let key = match self
            .directory
            .invite_workspace(&code)
            .await
            .map_err(unavailable)?
        {
            Some(ws)
                if self
                    .directory
                    .members_among(ws, &[principal])
                    .await
                    .map_err(unavailable)?
                    .is_empty() =>
            {
                self.joined_key(ws).await.map(|key| (ws, key))
            }
            _ => None,
        };
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let accepted = match Directory::accept(&mut tx, &code, principal).await {
            Ok(a) => a,
            Err(AcceptError::Unknown) => return Err(Error::NotFound(codes::UNKNOWN.into())),
            Err(AcceptError::Problem { problem, inviter }) => {
                let names = self.names(&[inviter]).await?;
                let who = names
                    .get(&inviter)
                    .map_or("the person who invited you", String::as_str);
                return Err(Error::Invalid(problem.message(who)));
            }
            Err(AcceptError::Database(e)) => return Err(Error::Unavailable(e)),
        };
        let workspace = accepted.workspace.id;
        let mut written = None;
        if accepted.joined {
            if Store::banned(&mut tx, workspace, principal)
                .await
                .map_err(unavailable)?
            {
                // Rolled back: nothing joined, nothing counted.
                return Err(Error::Forbidden(contract::BANNED));
            }
            let changes: Vec<Change> = accepted.facts.into_iter().map(Change::touch).collect();
            let pending = outbox::record(&mut tx, workspace, &changes)
                .await
                .map_err(unavailable)?;
            if let (Some(general), Some((ws, key))) = (accepted.workspace.default_channel_id, key)
                && ws == workspace
            {
                written = self
                    .write_joined(&mut tx, key, (workspace, general), principal)
                    .await?;
            }
            tx.commit().await.map_err(unavailable)?;
            self.access.committed(&pending);
            tracing::info!(%workspace, member = %principal, "joined with an invite");
        }
        let posted = written.map(published);
        let channel = match accepted.workspace.default_channel_id {
            Some(id) => self
                .conversation
                .names(&[id])
                .await
                .map_err(unavailable)?
                .remove(&id),
            None => None,
        };
        Ok(Joined {
            workspace: to_contract(accepted.workspace, channel),
            joined: accepted.joined,
            posted,
        })
    }

    /// Invite `code` before signing in.
    ///
    /// # Errors
    /// `Invalid` for text that isn't a code; `NotFound` for no such invite;
    /// `Unavailable` when a module fails.
    pub async fn preview_invite(&self, code: &str) -> Result<InvitePreview, Error> {
        let code = canonical(code)?;
        let p = self
            .directory
            .preview(&code)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(codes::UNKNOWN.into()))?;
        let names = self.names(&[p.created_by]).await?;
        Ok(InvitePreview {
            code: p.code,
            workspace_name: p.workspace_name,
            workspace_kind: p.workspace_kind.as_db().to_owned(),
            member_count: u32::try_from(p.member_count).unwrap_or(0),
            inviter: names.get(&p.created_by).cloned().unwrap_or_default(),
            expires_at_ms: p.expires_at_ms,
            problem: p.problem,
        })
    }
}
