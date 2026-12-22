//! Members and roles as a member reads them (slice 7.4: the `@` picker;
//! 4.3: the member list; `directory.fetch_members`, `access.fetch_roles`).
//!
//! - **Who may ask:** an active member of the workspace; anyone else (and
//!   an unknown workspace) gets `NOT_A_MEMBER`, so workspaces can't be
//!   probed.
//! - **Members, found by name:** directory gives the members (one index
//!   range scan), identity matches their names, sorts and pages them with
//!   the total (one statement), and access gives the roles each on the
//!   page holds, with when each ends (one statement; O8: everyone who
//!   sees the roles sees their ends, as `access.role_assigned` tells
//!   every member). Three reads, whatever the page; modules
//!   never read each other's tables. At the design point (100k members)
//!   typeahead moves to the people search index (docs/03 §9).
//! - **Some members by id** (3.4: a profile card's role): the same, among
//!   the people named only.
//! - **Those who hold a capability** (Transfer ownership's finder: who
//!   may manage the workspace): only for the owner, or a caller who may
//!   time members out or manage roles (everyone less a capability the
//!   base role holds would name who is timed out; they see timeouts or
//!   grants already); access gives who holds it by its grants,
//!   less those timed out (one statement, alongside directory's), and
//!   the owner, who holds every one, is added; the rest is the same, so
//!   the query, paging, total and groups count only them.
//! - **The member list** (4.3, `by_group`): access also gives each
//!   member's most senior hoisted role (one statement, alongside
//!   directory's), the gateway how the asker sees each one, and identity
//!   orders by group, presence, then name, with each group's total, in
//!   its one statement. Still four reads.
//! - **Roles:** most senior first, with their counts and every grant in
//!   force (10.1): three statements at once.

use std::collections::{HashMap, HashSet};

use kizuna_contract_access as roles;
use kizuna_contract_authz::Capability;
use kizuna_contract_directory as directory;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

impl Workspaces {
    /// `workspace` from the wire, with its owner, if `principal` is an
    /// active member of it.
    async fn member_of(
        &self,
        principal: Uuid,
        raw: &[u8],
        refused: &'static str,
    ) -> Result<(Uuid, Uuid), Error> {
        let workspace = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let view = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(refused))?;
        Ok((workspace, view.owner_id))
    }

    /// [`Workspaces::fetch_members_seen`] with everyone offline (the tests
    /// that don't look at presence).
    ///
    /// # Errors
    /// As [`Workspaces::fetch_members_seen`].
    #[cfg(test)]
    pub async fn fetch_members(
        &self,
        principal: Uuid,
        asked: &directory::FetchMembers,
    ) -> Result<directory::Members, Error> {
        self.fetch_members_seen(principal, asked, |ids| vec![OFFLINE; ids.len()])
            .await
    }

    /// As [`Workspaces::fetch_members`], with `presence` giving, for a
    /// grouped list, how `principal` sees each of the people asked about
    /// (0 online, 1 idle, 2 do not disturb, 3 offline; it lives in the
    /// gateway).
    ///
    /// # Errors
    /// `Invalid` for a malformed id, a query that's too long or an
    /// unknown capability (`UNKNOWN_CAPABILITY`); `Forbidden`
    /// (`NOT_A_MEMBER`, or `NO_CAPABILITY_FILTER` for a capability asked by
    /// someone who may not); `Unavailable` when a module fails.
    pub async fn fetch_members_seen(
        &self,
        principal: Uuid,
        asked: &directory::FetchMembers,
        presence: impl FnOnce(&[Uuid]) -> Vec<i16>,
    ) -> Result<directory::Members, Error> {
        let query = asked.query.trim();
        if query.chars().count() > directory::MEMBER_QUERY_MAX {
            return Err(Error::Invalid(directory::QUERY_TOO_LONG.into()));
        }
        let limit = match asked.limit {
            0 => directory::MEMBERS_PAGE_DEFAULT,
            n => n.min(directory::MEMBERS_PAGE_MAX),
        };
        let capability = if asked.capability.is_empty() {
            None
        } else {
            Some(
                Capability::from_name(&asked.capability)
                    .ok_or_else(|| Error::Invalid(directory::UNKNOWN_CAPABILITY.into()))?,
            )
        };
        let (workspace, owner) = self
            .member_of(principal, &asked.workspace_id, directory::NOT_A_MEMBER)
            .await?;
        // Timeouts (10.4), for those who may time people out; rules
        // screening (10.6), for those who may kick or time people out; a
        // capability's holders for the owner and those who see timeouts or
        // grants already (everyone less the base role's would name who is
        // timed out).
        let d = self
            .access
            .authorizer()
            .decide(
                principal,
                kizuna_module_access::Resource::Workspace(workspace),
            )
            .await;
        let times_out = d.can(Capability::TimeoutMembers);
        if capability.is_some()
            && principal != owner
            && !times_out
            && !d.can(Capability::ManageRoles)
        {
            return Err(Error::Forbidden(directory::NO_CAPABILITY_FILTER));
        }
        let only = if asked.principal_ids.is_empty() {
            None
        } else {
            if asked.principal_ids.len() > directory::MEMBERS_PAGE_MAX as usize {
                return Err(Error::Invalid(directory::TOO_MANY_MEMBERS.into()));
            }
            Some(
                asked
                    .principal_ids
                    .iter()
                    .map(|raw| Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into())))
                    .collect::<Result<HashSet<Uuid>, Error>>()?,
            )
        };
        let (rows, holders, hoisted) = tokio::try_join!(
            async {
                self.directory
                    .member_rows(workspace)
                    .await
                    .map_err(unavailable)
            },
            async {
                match capability {
                    Some(c) => self
                        .access
                        .store()
                        .holders(workspace, c)
                        .await
                        .map(Some)
                        .map_err(unavailable),
                    None => Ok(None),
                }
            },
            async {
                if asked.by_group {
                    self.access
                        .store()
                        .hoisted_roles(workspace)
                        .await
                        .map_err(unavailable)
                } else {
                    Ok(HashMap::new())
                }
            },
        )?;
        let mut ids: Vec<Uuid> = rows.iter().map(|r| r.principal_id).collect();
        if let Some(only) = &only {
            ids.retain(|id| only.contains(id));
        }
        // Those who hold the capability asked for: the owner holds every
        // one.
        if let Some(holders) = &holders {
            ids.retain(|id| *id == owner || holders.holds(*id));
        }
        let groups = asked.by_group.then(|| Groups::new(&hoisted, &ids));
        let seen = groups.as_ref().map(|_| presence(&ids));
        let ranks = groups
            .as_ref()
            .zip(seen.as_deref())
            .map(|(g, p)| identity_ranks(&g.of, p));
        let found = self
            .identity
            .store()
            .find_ranked(&ids, ranks, query, asked.offset, limit)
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
        let agreements = if times_out || d.can(Capability::KickMembers) {
            self.access
                .store()
                .agreements(workspace, &page)
                .await
                .map_err(unavailable)?
        } else {
            HashMap::new()
        };
        let timeouts: HashMap<Uuid, i64> = if times_out {
            self.access
                .store()
                .timeouts(workspace)
                .await
                .map_err(unavailable)?
                .into_iter()
                .map(|t| (t.principal, t.until_ms))
                .collect()
        } else {
            HashMap::new()
        };
        let rows: HashMap<Uuid, _> = rows.into_iter().map(|r| (r.principal_id, r)).collect();
        let role_of = |group: i32| {
            groups
                .as_ref()
                .map_or_else(Vec::new, |g| g.role_bytes(group))
        };
        let members = found
            .profiles
            .into_iter()
            .zip(found.group_of)
            .filter_map(|(p, group)| {
                let id = Uuid::from_slice(&p.principal_id).ok()?;
                let row = rows.get(&id)?;
                let (role_ids, role_until_ms) = held
                    .remove(&id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(r, until)| (r.as_bytes().to_vec(), until.unwrap_or(0)))
                    .unzip();
                Some(directory::Member {
                    principal_id: p.principal_id,
                    username: p.username,
                    display_name: p.display_name,
                    nickname: row.nickname.clone().unwrap_or_default(),
                    joined_at_ms: row.joined_at_ms,
                    role_ids,
                    role_until_ms,
                    group_role_id: role_of(group),
                    timed_out_until_ms: timeouts.get(&id).copied().unwrap_or(0),
                    awaiting_rules: agreements.get(&id).is_some_and(|a| a.waiting()),
                    rules_agreed_at_ms: agreements
                        .get(&id)
                        .and_then(|a| a.agreed_at_ms)
                        .unwrap_or(0),
                })
            })
            .collect();
        let groups = if asked.by_group {
            found
                .groups
                .into_iter()
                .map(|(group, total)| directory::MemberGroup {
                    role_id: role_of(group),
                    total,
                })
                .collect()
        } else {
            Vec::new()
        };
        Ok(directory::Members {
            members,
            total: found.total,
            groups,
        })
    }

    /// The asked workspace's roles, most senior first, as `principal` (a
    /// member) reads them: with how many hold each, every grant in force
    /// and the caller's position (10.1).
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`NOT_A_MEMBER`);
    /// `Unavailable` when a module fails.
    pub async fn fetch_roles(
        &self,
        principal: Uuid,
        asked: &roles::FetchRoles,
    ) -> Result<roles::Roles, Error> {
        let workspace =
            Uuid::from_slice(&asked.workspace_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let standing = self.standing(principal, workspace).await?;
        self.roles_of_workspace(standing).await
    }
}

/// How the asker sees someone offline (the presence order's last).
#[cfg(test)]
pub const OFFLINE: i16 = 3;

/// The member list's groups (4.3): the hoisted roles held, most senior
/// first (by position, then id), then everyone else.
struct Groups {
    /// The hoisted roles in group order.
    roles: Vec<Uuid>,
    /// Each id's group (an index into `roles`; `roles.len()`: everyone
    /// else).
    of: Vec<i32>,
}

impl Groups {
    fn new(hoisted: &HashMap<Uuid, (Uuid, i32)>, ids: &[Uuid]) -> Self {
        let mut held: Vec<(i32, Uuid)> = hoisted
            .values()
            .map(|(role, position)| (*position, *role))
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        held.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let roles: Vec<Uuid> = held.into_iter().map(|(_, role)| role).collect();
        let index: HashMap<Uuid, i32> = roles.iter().zip(0..).map(|(role, i)| (*role, i)).collect();
        let rest = i32::try_from(roles.len()).unwrap_or(i32::MAX);
        let of = ids
            .iter()
            .map(|id| {
                hoisted
                    .get(id)
                    .and_then(|(role, _)| index.get(role))
                    .copied()
                    .unwrap_or(rest)
            })
            .collect();
        Self { roles, of }
    }

    /// The group's role as on the wire; empty for everyone else.
    fn role_bytes(&self, group: i32) -> Vec<u8> {
        usize::try_from(group)
            .ok()
            .and_then(|i| self.roles.get(i))
            .map_or_else(Vec::new, |role| role.as_bytes().to_vec())
    }
}

fn identity_ranks<'a>(group: &'a [i32], presence: &'a [i16]) -> kizuna_module_identity::Ranks<'a> {
    kizuna_module_identity::Ranks { group, presence }
}

#[cfg(test)]
#[path = "members_tests.rs"]
pub(super) mod members_tests;

#[cfg(test)]
#[path = "members_groups_tests.rs"]
mod members_groups_tests;

#[cfg(test)]
#[path = "members_holding_tests.rs"]
mod members_holding_tests;
