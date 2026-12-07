//! Invite by username (slice 4.7): finding people on the server, and
//! personal invites to them. The app joins identity (who exists, their
//! profiles), directory (memberships, the invites) and access (who may
//! invite, bans).
//!
//! - **Search** needs a signed-in person; asked about a workspace, a member
//!   of it, and each person found says whether they are in it or invited.
//!   Profiles only (what any co-member sees), never an email.
//! - **Inviting** needs manage_invites. Each person named gets a personal
//!   invite (one use, theirs alone, [`PERSONAL_INVITE_S`]) unless they are
//!   in already, hold one already, are banned there, or don't exist; the
//!   answer sorts them so. The invites commit together; the caller tells
//!   each invitee ([`Invited::told`]).
//! - **Your invites** are those to you that still work; declining one
//!   stops it.

use std::collections::HashSet;

use kizuna_contract_directory::{
    self as contract, BAD_INVITEES, INVITE_MEMBERS_MAX, PERSONAL_INVITE_S,
};
use kizuna_contract_identity::people;
use kizuna_module_access::Store;
use kizuna_module_directory::Directory;
use uuid::Uuid;

use super::invites::{canonical, workspace_id};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// Who was invited, and what each invitee is told.
#[derive(Debug, Clone, PartialEq)]
pub struct Invited {
    pub sent: contract::InvitesSent,
    /// Each new invite and the person it's for.
    pub told: Vec<(Uuid, contract::PersonalInvite)>,
}

/// The ids named, each once in the order first named.
fn named(ids: &[Vec<u8>]) -> Result<Vec<Uuid>, Error> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in ids {
        let id = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        if seen.insert(id) {
            out.push(id);
        }
    }
    if out.is_empty() || out.len() > INVITE_MEMBERS_MAX {
        return Err(Error::Invalid(BAD_INVITEES.into()));
    }
    Ok(out)
}

fn bytes(ids: &[Uuid]) -> Vec<Vec<u8>> {
    ids.iter().map(|id| id.as_bytes().to_vec()).collect()
}

/// A code for a new invite (as links have; `codes::code_from`).
fn new_code() -> String {
    let random = Uuid::new_v4();
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&random.as_bytes()[..8]);
    kizuna_contract_directory::invites::code_from(bytes)
}

impl Workspaces {
    /// People on the server matching `asked.query`, for inviting.
    ///
    /// # Errors
    /// `Invalid` for a query too short or long, or a malformed id;
    /// `Forbidden` asked about a workspace they aren't in; `Unavailable`
    /// when a module fails.
    pub async fn search_people(
        &self,
        principal: Uuid,
        asked: &people::SearchPeople,
    ) -> Result<people::People, Error> {
        let query = people::query(&asked.query).map_err(|why| Error::Invalid(why.into()))?;
        let workspace = if asked.workspace_id.is_empty() {
            None
        } else {
            let workspace = workspace_id(&asked.workspace_id)?;
            self.directory
                .membership(workspace, principal)
                .await
                .map_err(unavailable)?
                .ok_or(Error::Forbidden(contract::NOT_A_MEMBER))?;
            Some(workspace)
        };
        let limit = match asked.limit {
            0 => people::PEOPLE_DEFAULT,
            n => n.min(people::PEOPLE_MAX),
        };
        let found = self
            .identity
            .store()
            .search_people(query, limit, principal)
            .await
            .map_err(unavailable)?;
        let (members, invited) = match workspace {
            Some(workspace) => {
                let ids: Vec<Uuid> = found
                    .iter()
                    .filter_map(|p| Uuid::from_slice(&p.principal_id).ok())
                    .collect();
                let members: HashSet<Uuid> = self
                    .directory
                    .members_among(workspace, &ids)
                    .await
                    .map_err(unavailable)?
                    .into_iter()
                    .collect();
                // Who holds an invite is the inviters' to know (10.4
                // follow-up): only with manage_invites.
                let invited = if self
                    .may(
                        principal,
                        workspace,
                        kizuna_contract_authz::Capability::ManageInvites,
                    )
                    .await
                {
                    self.directory
                        .invited_among(workspace, &ids)
                        .await
                        .map_err(unavailable)?
                } else {
                    HashSet::new()
                };
                (members, invited)
            }
            None => (HashSet::new(), HashSet::new()),
        };
        Ok(people::People {
            people: found
                .into_iter()
                .map(|profile| {
                    let id = Uuid::from_slice(&profile.principal_id).unwrap_or_default();
                    people::PersonFound {
                        member: members.contains(&id),
                        invited: invited.contains(&id),
                        profile: Some(profile),
                    }
                })
                .collect(),
        })
    }

    /// Personal invites to `workspace` for the people `asked` names, from
    /// `principal`.
    ///
    /// # Errors
    /// `Invalid` for no one or too many, or a malformed id; `Forbidden`
    /// without manage_invites; `Unavailable` when a module fails.
    pub async fn invite_members(
        &self,
        principal: Uuid,
        asked: &contract::InviteMembers,
    ) -> Result<Invited, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let wanted = named(&asked.principal_ids)?;
        self.manages_invites(principal, workspace).await?;
        let Some(place) = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
        else {
            return Err(Error::Forbidden(contract::NOT_A_MEMBER));
        };
        let exist: HashSet<Uuid> = self
            .identity
            .store()
            .profiles(&wanted)
            .await
            .map_err(unavailable)?
            .iter()
            .filter_map(|p| Uuid::from_slice(&p.principal_id).ok())
            .collect();
        let members: HashSet<Uuid> = self
            .directory
            .members_among(workspace, &wanted)
            .await
            .map_err(unavailable)?
            .into_iter()
            .collect();
        let before = self
            .directory
            .invited_among(workspace, &wanted)
            .await
            .map_err(unavailable)?;
        let inviter = self
            .names(&[principal])
            .await?
            .remove(&principal)
            .unwrap_or_default();

        let mut sent = contract::InvitesSent::default();
        let mut made = Vec::new();
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        for person in wanted {
            if members.contains(&person) {
                sent.members.push(person.as_bytes().to_vec());
            } else if before.contains(&person) {
                sent.invited_before.push(person.as_bytes().to_vec());
            } else if !exist.contains(&person)
                || Store::banned(&mut tx, workspace, person)
                    .await
                    .map_err(unavailable)?
            {
                sent.not_invited.push(person.as_bytes().to_vec());
            } else {
                let (code, at) = self
                    .invite_person(&mut tx, workspace, principal, person)
                    .await?;
                made.push((person, code, at));
            }
        }
        tx.commit().await.map_err(unavailable)?;

        let invited: Vec<Uuid> = made.iter().map(|(p, ..)| *p).collect();
        sent.invited = bytes(&invited);
        let told = made
            .into_iter()
            .map(|(person, code, (created_at_ms, expires_at_ms))| {
                let invite = contract::PersonalInvite {
                    code,
                    workspace_id: workspace.as_bytes().to_vec(),
                    workspace_name: place.name.clone(),
                    kind: place.kind.into(),
                    member_count: u32::try_from(place.member_count).unwrap_or(0),
                    icon_colour: place.icon_colour.and_then(|c| u32::try_from(c).ok()),
                    invited_by: principal.as_bytes().to_vec(),
                    invited_by_name: inviter.clone(),
                    created_at_ms,
                    expires_at_ms,
                };
                (person, invite)
            })
            .collect();
        if !invited.is_empty() {
            tracing::info!(%workspace, by = %principal, count = invited.len(), "people invited");
        }
        Ok(Invited { sent, told })
    }

    /// One personal invite, in `tx`, trying three codes.
    async fn invite_person(
        &self,
        tx: &mut sqlx::PgConnection,
        workspace: Uuid,
        by: Uuid,
        person: Uuid,
    ) -> Result<(String, (i64, i64)), Error> {
        for _ in 0..3 {
            let code = new_code();
            if let Some(at) =
                Directory::invite_person_in(tx, &code, workspace, by, person, PERSONAL_INVITE_S)
                    .await
                    .map_err(unavailable)?
            {
                return Ok((code, at));
            }
        }
        Err(Error::Unavailable(
            "three invite codes in a row were taken".into(),
        ))
    }

    /// The personal invites to `principal` they can still accept.
    ///
    /// # Errors
    /// `Unavailable` when a module fails.
    pub async fn my_invites(&self, principal: Uuid) -> Result<contract::MyInvites, Error> {
        let mine = self
            .directory
            .my_invites(principal)
            .await
            .map_err(unavailable)?;
        let by: Vec<Uuid> = mine.iter().map(|i| i.invited_by).collect();
        let names = self.names(&by).await?;
        Ok(contract::MyInvites {
            invites: mine
                .into_iter()
                .map(|i| contract::PersonalInvite {
                    invited_by_name: names.get(&i.invited_by).cloned().unwrap_or_default(),
                    code: i.code,
                    workspace_id: i.workspace_id.as_bytes().to_vec(),
                    workspace_name: i.workspace_name,
                    kind: i.kind.into(),
                    member_count: u32::try_from(i.member_count).unwrap_or(0),
                    icon_colour: i.icon_colour.and_then(|c| u32::try_from(c).ok()),
                    invited_by: i.invited_by.as_bytes().to_vec(),
                    created_at_ms: i.created_at_ms,
                    expires_at_ms: i.expires_at_ms,
                })
                .collect(),
        })
    }

    /// `principal` turns down their invite `code` (one gone already is
    /// fine); the answer is what's left.
    ///
    /// # Errors
    /// `Invalid` for a code that isn't one; `Unavailable` when a module
    /// fails.
    pub async fn decline_invite(
        &self,
        principal: Uuid,
        code: &str,
    ) -> Result<contract::MyInvites, Error> {
        let code = canonical(code)?;
        if self
            .directory
            .decline(principal, &code)
            .await
            .map_err(unavailable)?
        {
            tracing::info!(by = %principal, "invite declined");
        }
        self.my_invites(principal).await
    }
}

#[cfg(test)]
#[path = "people_tests.rs"]
mod tests;
