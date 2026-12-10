//! A workspace's roles (slice 4.1; the editor 10.1): what they are, who
//! holds them and what each may do.

use kizuna_contract_access::roles as wire;

use super::{Subject, limits};
use crate::backend::{PersonId, RoleId, WorkspaceId};

/// A role of a workspace (the catalog's `Role`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    pub id: RoleId,
    pub workspace: WorkspaceId,
    pub name: String,
    /// `0xRRGGBB`; `None`: no colour of its own.
    pub colour: Option<u32>,
    /// Higher is more senior; the base role ("Member") is 0, at the bottom.
    pub position: i32,
    /// Held by every member: it keeps its name and place.
    pub is_base: bool,
    /// Its holders show apart in the member list.
    pub hoist: bool,
    /// Anyone may @mention it.
    pub mentionable: bool,
    /// How many hold it (the base role: every member).
    pub member_count: u32,
}

/// A role someone holds, and until when (`None`: for good).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldRole {
    pub role: RoleId,
    /// Unix ms; `None`: for good.
    pub until_ms: Option<i64>,
}

/// The roles someone holds in a workspace besides the base role, most
/// senior first (the catalog's `RoleAssignment`, per person).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberRoles {
    pub workspace: WorkspaceId,
    pub person: PersonId,
    pub roles: Vec<HeldRole>,
}

/// Something a role or a person may do in a workspace
/// (the catalog's `WorkspaceGrant`): one of [`super::CAPABILITIES`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceGrant {
    pub workspace: WorkspaceId,
    pub capability: String,
    pub to: Subject,
    /// Unix ms; `None`: for good (revoked: always `None`).
    pub until_ms: Option<i64>,
}

impl WorkspaceGrant {
    /// Checked as the server checks it before who may: a capability it
    /// knows. The end is the server's to check (it reads the clock).
    ///
    /// # Errors
    /// [`limits::UNKNOWN_CAPABILITY`].
    pub fn check(&self) -> Result<(), &'static str> {
        if super::CAPABILITIES.contains(&self.capability.as_str()) {
            Ok(())
        } else {
            Err(limits::UNKNOWN_CAPABILITY)
        }
    }
}

/// A workspace's roles, most senior first and the base role last, what
/// each may do, and where the person stands among them
/// (`access.fetch_roles`; `access.reorder_roles` answers with it too).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roles {
    pub workspace: WorkspaceId,
    pub roles: Vec<Role>,
    pub grants: Vec<WorkspaceGrant>,
    /// The person's most senior role's position
    /// ([`limits::OWNER_POSITION`] for the owner): they may change only
    /// what is below it.
    pub my_position: i32,
}

impl Roles {
    /// Role `id`, if it is one of these.
    #[must_use]
    pub fn get(&self, id: RoleId) -> Option<&Role> {
        self.roles.iter().find(|r| r.id == id)
    }

    /// The base role ("Member").
    #[must_use]
    pub fn base(&self) -> Option<&Role> {
        self.roles.iter().find(|r| r.is_base)
    }

    /// What `to` may do, in the contract's order of capabilities.
    #[must_use]
    pub fn granted(&self, to: Subject) -> Vec<&str> {
        super::CAPABILITIES
            .into_iter()
            .filter(|c| self.grants.iter().any(|g| g.to == to && g.capability == *c))
            .collect()
    }

    /// The roles in seniority again (most senior first, the base role
    /// last), whatever order they came in.
    pub fn sort(&mut self) {
        self.roles
            .sort_by(|a, b| b.position.cmp(&a.position).then(a.id.cmp(&b.id)));
    }
}

/// The most senior role among `held` that isn't the base role (the
/// catalog's `member_top_role`): its name and colour for badges, chips and
/// the member list; `None` with only the base role.
#[must_use]
pub fn top_role<'a>(roles: &'a [Role], held: &[RoleId]) -> Option<&'a Role> {
    roles
        .iter()
        .filter(|r| !r.is_base && held.contains(&r.id))
        .max_by_key(|r| (r.position, std::cmp::Reverse(r.id)))
}

/// A new role (`access.create_role`): made just above the base role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleDraft {
    pub workspace: WorkspaceId,
    /// The rules of [`limits::role_name`].
    pub name: String,
    pub colour: Option<u32>,
    pub mentionable: bool,
    pub hoist: bool,
}

impl RoleDraft {
    /// Checked by the contract's rules, in the server's order (name,
    /// colour).
    ///
    /// # Errors
    /// The first that breaks its rule, in the server's words.
    pub fn check(&self) -> Result<(), &'static str> {
        wire::role_name(&self.name)?;
        check_colour(self.colour)
    }
}

/// A change to a role (`access.update_role`): what is set changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleChange {
    pub role: RoleId,
    pub name: Option<String>,
    /// `Some(None)` takes its colour away.
    pub colour: Option<Option<u32>>,
    pub mentionable: Option<bool>,
    pub hoist: Option<bool>,
}

impl RoleChange {
    /// A change to `role` that changes nothing yet.
    #[must_use]
    pub fn of(role: RoleId) -> Self {
        Self {
            role,
            name: None,
            colour: None,
            mentionable: None,
            hoist: None,
        }
    }

    /// Checked by the contract's rules, in the server's order.
    ///
    /// # Errors
    /// As [`RoleDraft::check`].
    pub fn check(&self) -> Result<(), &'static str> {
        if let Some(name) = &self.name {
            wire::role_name(name)?;
        }
        check_colour(self.colour.flatten())
    }
}

/// A colour the contract takes: `0xRRGGBB`.
fn check_colour(colour: Option<u32>) -> Result<(), &'static str> {
    match colour {
        None => Ok(()),
        Some(c) => wire::colour(i32::try_from(c).unwrap_or(-1)).map(|_| ()),
    }
}

/// The roles someone is to hold (`access.set_member_roles`), checked as
/// the server checks them first: at most [`limits::HELD_MAX`], each once.
///
/// # Errors
/// [`limits::BAD_HELD`].
pub fn check_held(roles: &[HeldRole]) -> Result<(), &'static str> {
    let twice = roles.iter().enumerate().any(|(i, held)| {
        roles
            .get(..i)
            .is_some_and(|before| before.iter().any(|r| r.role == held.role))
    });
    if roles.len() > limits::HELD_MAX || twice {
        Err(limits::BAD_HELD)
    } else {
        Ok(())
    }
}

/// A new order of a workspace's roles (`access.reorder_roles`): each named
/// once (that every role but the base is named is the server's to say).
///
/// # Errors
/// [`limits::BAD_ORDER`].
pub fn check_order(order: &[RoleId]) -> Result<(), &'static str> {
    let twice = order
        .iter()
        .enumerate()
        .any(|(i, id)| order.get(..i).is_some_and(|before| before.contains(id)));
    if twice {
        Err(limits::BAD_ORDER)
    } else {
        Ok(())
    }
}

/// A role deleted (`access.delete_role`'s answer and
/// `access.role_deleted`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleDeleted {
    pub workspace: WorkspaceId,
    pub role: RoleId,
}
