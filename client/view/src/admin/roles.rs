//! Roles (slice 10.1; the sample's `admin.roles`; docs/04 §9.4 *Permission matrix* and
//! *Reordering*): the hierarchy, most senior first and the base role last, each with how many
//! hold it; the selected role's editor (its name, whether anyone may mention it, whether its
//! holders show apart, Move up and Move down, Delete); and who can do what, by role.
//!
//! Zanzibar's way (ADR 028, the owner's decision): a role is a group of people, and each box of
//! the matrix is a grant of a capability to a role. The owner is a person, not a role, and
//! above every role. A role at or above the person's most senior one can't be changed by them:
//! its row and column say so and its controls are disabled (the server checks again).
//!
//! - **Topics:** [`Topic::Access`] (the roles, the grants, where the person stands, whether
//!   they may manage roles), [`Topic::Workspaces`] (the owner).

use kizuna_client_core::backend::access::CAPABILITIES;
use kizuna_client_core::backend::access::limits::{
    NO_ROLE_OF_YOUR_OWN, NOT_YOURS_TO_SHARE, OWNER_POSITION, ROLE_ABOVE,
};
use kizuna_client_core::backend::{Role, RoleId, Roles, Subject, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::Fetch;

use super::words as w;
use super::{Loading, May, owns};
use crate::ViewModel;

/// The capability changing roles needs.
pub const MANAGE_ROLES: &str = "manage_roles";

/// Which workspace, and which role is selected (none: the first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RolesArgs {
    pub workspace: WorkspaceId,
    pub selected: Option<RoleId>,
}

/// One row of the hierarchy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRow {
    pub id: RoleId,
    pub name: String,
    /// "3 members".
    pub members: String,
    /// Its colour (`0xRRGGBB`), a dot before its name; `None`: none of its own.
    pub colour: Option<u32>,
    /// "Admin, 3 members".
    pub a11y_label: String,
    /// Held by every member ("Member"): it keeps its name and place.
    pub is_base: bool,
    /// At or above the person's most senior role: they can't change it.
    pub locked: bool,
}

/// The selected role's editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleEditor {
    pub id: RoleId,
    /// "Edit Admin".
    pub heading: String,
    pub name: String,
    pub mentionable: bool,
    /// "@Admin notifies everyone who has it."
    pub mention_line: String,
    pub hoist: bool,
    pub is_base: bool,
    /// The person may change it; otherwise every control is disabled, saying why.
    pub may: May,
    pub move_up: bool,
    pub move_down: bool,
    /// "Delete Moderator?"
    pub delete_title: String,
}

/// One column of the matrix: a role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixColumn {
    pub role: RoleId,
    pub name: String,
    /// Its colour (`0xRRGGBB`), a dot before its name in the header.
    pub colour: Option<u32>,
    /// Its boxes can't be changed by the person.
    pub locked: bool,
}

/// Who can do what, by role: capabilities down the side, roles across the top.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Matrix {
    /// The capabilities, in the contract's order, and their names.
    pub capabilities: Vec<(&'static str, &'static str)>,
    pub columns: Vec<MatrixColumn>,
    /// By capability, then role.
    pub granted: Vec<bool>,
    /// By capability: the person can't share it, not holding it themself (the contract's
    /// [`NOT_YOURS_TO_SHARE`]); its row's boxes are locked.
    pub not_yours: Vec<bool>,
}

impl Matrix {
    /// Whether column `role` has capability `capability` (both counted from 0).
    #[must_use]
    pub fn is_granted(&self, capability: usize, role: usize) -> bool {
        self.granted
            .get(capability * self.columns.len() + role)
            .copied()
            .unwrap_or(false)
    }

    /// Whether the box of capability `capability` for column `role` can't be changed: its role
    /// is at or above the person's, or the person doesn't hold the capability.
    #[must_use]
    pub fn is_locked(&self, capability: usize, role: usize) -> bool {
        self.columns.get(role).is_none_or(|c| c.locked)
            || self.not_yours.get(capability).copied().unwrap_or(true)
    }

    /// Why capability `capability`'s boxes are locked, if the person doesn't hold it.
    #[must_use]
    pub fn row_why(&self, capability: usize) -> Option<&'static str> {
        self.not_yours
            .get(capability)
            .copied()
            .unwrap_or(false)
            .then_some(NOT_YOURS_TO_SHARE)
    }
}

/// The roles page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolesModel {
    pub workspace: WorkspaceId,
    pub state: Loading,
    /// Why the roles didn't load.
    pub error: Option<String>,
    pub rows: Vec<RoleRow>,
    pub selected: Option<usize>,
    pub editor: Option<RoleEditor>,
    pub matrix: Matrix,
    /// Making a role.
    pub create: May,
}

impl RolesModel {
    /// The roles but the base one, most senior first, with `role` moved one place `up` (or
    /// down): the order `access.reorder_roles` takes; `None` if it can't move so.
    #[must_use]
    pub fn moved(&self, role: RoleId, up: bool) -> Option<Vec<RoleId>> {
        let mut order: Vec<RoleId> = self
            .rows
            .iter()
            .filter(|r| !r.is_base)
            .map(|r| r.id)
            .collect();
        let at = order.iter().position(|id| *id == role)?;
        let to = if up { at.checked_sub(1)? } else { at + 1 };
        let other = self.rows.iter().find(|r| Some(&r.id) == order.get(to))?;
        if other.locked {
            return None;
        }
        order.swap(at, to);
        Some(order)
    }

    /// The roles but the base one, most senior first, with the role at row `from` dragged to
    /// row `to`: the order `access.reorder_roles` takes; `None` if it can't land there (the
    /// same place, past the base role, or across a role the person can't change).
    #[must_use]
    pub fn dragged(&self, from: usize, to: usize) -> Option<Vec<RoleId>> {
        if from == to {
            return None;
        }
        let (low, high) = (from.min(to), from.max(to));
        let passed = self.rows.get(low..=high)?;
        if passed.iter().any(|r| r.locked || r.is_base) {
            return None;
        }
        let mut order: Vec<RoleId> = self
            .rows
            .iter()
            .filter(|r| !r.is_base)
            .map(|r| r.id)
            .collect();
        let role = order.remove(from);
        order.insert(to, role);
        Some(order)
    }
}

/// The capability `name`'s words ("Manage channels").
#[must_use]
pub fn capability_label(name: &str) -> &'static str {
    w::CAPABILITY_LABELS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(w::UNKNOWN_CAPABILITY, |(_, label)| label)
}

impl ViewModel for RolesModel {
    type Args = RolesArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![Topic::Workspaces, Topic::Access(args.workspace)]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let ws = args.workspace;
        let access = engine.access();
        let you_own = owns(engine, ws);
        let manage = if you_own {
            May::yes()
        } else {
            May::of(engine, ws, MANAGE_ROLES)
        };
        let Some(roles) = access.roles(ws) else {
            let error = access.error(Fetch::Roles(ws)).map(str::to_owned);
            return Self {
                workspace: ws,
                state: if error.is_some() {
                    Loading::Failed
                } else {
                    Loading::Loading
                },
                error,
                rows: Vec::new(),
                selected: None,
                editor: None,
                matrix: Matrix::default(),
                create: manage,
            };
        };
        let mine = if you_own {
            OWNER_POSITION
        } else {
            roles.my_position
        };
        // A new role goes just above the base one: under a role of the person's own.
        let create = if manage.yes && mine <= 0 {
            May::no(NO_ROLE_OF_YOUR_OWN)
        } else {
            manage.clone()
        };
        let holds = |capability: &str| you_own || May::of(engine, ws, capability).yes;
        let locked = |role: &Role| !manage.yes || role.position >= mine;
        let rows: Vec<RoleRow> = roles
            .roles
            .iter()
            .map(|r| {
                let members = w::members_count(r.member_count);
                RoleRow {
                    id: r.id,
                    a11y_label: format!("{}, {members}", r.name),
                    name: r.name.clone(),
                    members,
                    colour: r.colour,
                    is_base: r.is_base,
                    locked: locked(r),
                }
            })
            .collect();
        let selected = args
            .selected
            .and_then(|id| rows.iter().position(|r| r.id == id))
            .or_else(|| (!rows.is_empty()).then_some(0));
        let mut model = Self {
            workspace: ws,
            state: Loading::Ready,
            error: None,
            selected,
            editor: None,
            matrix: matrix(roles, &locked, &holds),
            create,
            rows,
        };
        model.editor = selected
            .and_then(|i| roles.roles.get(i))
            .map(|role| editor(&model, role, &manage, locked(role)));
        model
    }
}

/// The editor of `role`.
fn editor(model: &RolesModel, role: &Role, manage: &May, locked: bool) -> RoleEditor {
    let may = if !manage.yes {
        manage.clone()
    } else if locked {
        May::no(ROLE_ABOVE)
    } else {
        May::yes()
    };
    let can_move = |up| may.yes && !role.is_base && model.moved(role.id, up).is_some();
    RoleEditor {
        id: role.id,
        heading: format!("{} {}", w::EDIT, role.name),
        name: role.name.clone(),
        mentionable: role.mentionable,
        mention_line: if role.mentionable {
            format!("@{} {}", role.name, w::MENTION_ON)
        } else {
            w::MENTION_OFF.to_owned()
        },
        hoist: role.hoist,
        is_base: role.is_base,
        move_up: can_move(true),
        move_down: can_move(false),
        delete_title: format!("{} {}?", w::DELETE, role.name),
        may,
    }
}

/// The matrix of `roles`, its columns locked as `locked` says and its rows unless the person
/// `holds` the capability.
fn matrix(roles: &Roles, locked: &dyn Fn(&Role) -> bool, holds: &dyn Fn(&str) -> bool) -> Matrix {
    let columns: Vec<MatrixColumn> = roles
        .roles
        .iter()
        .map(|r| MatrixColumn {
            role: r.id,
            name: r.name.clone(),
            colour: r.colour,
            locked: locked(r),
        })
        .collect();
    let mut granted = Vec::with_capacity(CAPABILITIES.len() * columns.len());
    for capability in CAPABILITIES {
        for column in &columns {
            granted.push(
                roles
                    .grants
                    .iter()
                    .any(|g| g.capability == capability && g.to == Subject::Role(column.role)),
            );
        }
    }
    Matrix {
        capabilities: CAPABILITIES
            .iter()
            .map(|c| (*c, capability_label(c)))
            .collect(),
        columns,
        granted,
        not_yours: CAPABILITIES.iter().map(|c| !holds(c)).collect(),
    }
}
