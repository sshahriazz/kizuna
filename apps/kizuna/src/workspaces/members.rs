//! Members and roles as a member reads them (slice 7.4: the `@` picker;
//! `directory.fetch_members`, `access.fetch_roles`).
//!
//! - **Who may ask:** an active member of the workspace; anyone else (and
//!   an unknown workspace) gets `NOT_A_MEMBER`, so workspaces can't be
//!   probed.
//! - **Members, found by name:** directory gives the members (one index
//!   range scan), identity matches their names, sorts and pages them with
//!   the total (one statement), and access gives the roles each on the
//!   page holds (one statement). Three reads, whatever the page; modules
//!   never read each other's tables. At the design point (100k members)
//!   typeahead moves to the people search index (docs/03 §9).
//! - **Some members by id** (3.4: a profile card's role): the same, among
//!   the people named only.
//! - **Roles:** one statement, most senior first.

use std::collections::{HashMap, HashSet};

use kizuna_contract_access as roles;
use kizuna_contract_directory as directory;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

impl Workspaces {
    /// `workspace` from the wire, if `principal` is an active member of it.
    async fn member_of(
        &self,
        principal: Uuid,
        raw: &[u8],
        refused: &'static str,
    ) -> Result<Uuid, Error> {
        let workspace = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        self.directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(refused))?;
        Ok(workspace)
    }

    /// The members of the asked workspace matching its query, a page of
    /// them with the total, as `principal` (a member) reads them.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or a query that's too long;
    /// `Forbidden` (`NOT_A_MEMBER`); `Unavailable` when a module fails.
    pub async fn fetch_members(
        &self,
        principal: Uuid,
        asked: &directory::FetchMembers,
    ) -> Result<directory::Members, Error> {
        let query = asked.query.trim();
        if query.chars().count() > directory::MEMBER_QUERY_MAX {
            return Err(Error::Invalid(directory::QUERY_TOO_LONG.into()));
        }
        let limit = match asked.limit {
            0 => directory::MEMBERS_PAGE_DEFAULT,
            n => n.min(directory::MEMBERS_PAGE_MAX),
        };
        let workspace = self
            .member_of(principal, &asked.workspace_id, directory::NOT_A_MEMBER)
            .await?;
        let rows = self
            .directory
            .member_rows(workspace)
            .await
            .map_err(unavailable)?;
        let mut ids: Vec<Uuid> = rows.iter().map(|r| r.principal_id).collect();
        if !asked.principal_ids.is_empty() {
            if asked.principal_ids.len() > directory::MEMBERS_PAGE_MAX as usize {
                return Err(Error::Invalid(directory::TOO_MANY_MEMBERS.into()));
            }
            let only = asked
                .principal_ids
                .iter()
                .map(|raw| Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into())))
                .collect::<Result<HashSet<Uuid>, Error>>()?;
            ids.retain(|id| only.contains(id));
        }
        let found = self
            .identity
            .store()
            .find_among(&ids, query, asked.offset, limit)
            .await
            .map_err(unavailable)?;
        let page: Vec<Uuid> = found
            .profiles
            .iter()
            .filter_map(|p| Uuid::from_slice(&p.principal_id).ok())
            .collect();
        let mut held = self
            .access
            .store()
            .held_roles(workspace, &page)
            .await
            .map_err(unavailable)?;
        let rows: HashMap<Uuid, _> = rows.into_iter().map(|r| (r.principal_id, r)).collect();
        let members = found
            .profiles
            .into_iter()
            .filter_map(|p| {
                let id = Uuid::from_slice(&p.principal_id).ok()?;
                let row = rows.get(&id)?;
                Some(directory::Member {
                    principal_id: p.principal_id,
                    username: p.username,
                    display_name: p.display_name,
                    nickname: row.nickname.clone().unwrap_or_default(),
                    joined_at_ms: row.joined_at_ms,
                    role_ids: held
                        .remove(&id)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|r| r.as_bytes().to_vec())
                        .collect(),
                })
            })
            .collect();
        Ok(directory::Members {
            members,
            total: found.total,
        })
    }

    /// The asked workspace's roles, most senior first, as `principal` (a
    /// member) reads them.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`NOT_A_MEMBER`);
    /// `Unavailable` when a module fails.
    pub async fn fetch_roles(
        &self,
        principal: Uuid,
        asked: &roles::FetchRoles,
    ) -> Result<roles::Roles, Error> {
        let workspace = self
            .member_of(principal, &asked.workspace_id, roles::NOT_A_MEMBER)
            .await?;
        let rows = self
            .access
            .store()
            .roles(workspace)
            .await
            .map_err(unavailable)?;
        Ok(roles::Roles {
            roles: rows
                .into_iter()
                .map(|r| roles::Role {
                    id: r.id.as_bytes().to_vec(),
                    workspace_id: workspace.as_bytes().to_vec(),
                    name: r.name,
                    colour: r.color,
                    position: r.position,
                    is_base: r.is_base,
                    hoist: r.hoist,
                    mentionable: r.mentionable,
                })
                .collect(),
        })
    }
}

#[cfg(test)]
#[path = "members_tests.rs"]
mod members_tests;
