//! The role editor (slice 10.1): the payloads of
//! `proto/kizuna/access/v1/role_editor.proto` (the op table is there) and
//! the rules the apps and the server both check.

use kizuna_contract_envelope::text::line;

pub use super::generated::{
    CreateRole, DeleteRole, Grant, HeldRole, MemberRoles, ReorderRoles, Revoke, RoleDeleted,
    SetMemberRoles, UpdateRole, WorkspaceGrant,
};

/// `Command.type`: [`CreateRole`] → `Role`.
pub const CREATE_ROLE: &str = "access.create_role";
/// `Command.type`: [`UpdateRole`] → `Role`.
pub const UPDATE_ROLE: &str = "access.update_role";
/// `Command.type`: [`ReorderRoles`] → `Roles`.
pub const REORDER_ROLES: &str = "access.reorder_roles";
/// `Command.type`: [`DeleteRole`] → [`RoleDeleted`].
pub const DELETE_ROLE: &str = "access.delete_role";
/// `Command.type`: [`SetMemberRoles`] → [`MemberRoles`].
pub const SET_MEMBER_ROLES: &str = "access.set_member_roles";
/// `Command.type`: [`Grant`] → [`WorkspaceGrant`].
pub const GRANT: &str = "access.grant";
/// `Command.type`: [`Revoke`] → [`WorkspaceGrant`].
pub const REVOKE: &str = "access.revoke";

/// `Event.type`: `Role`.
pub const ROLE_CREATED: &str = "access.role_created";
/// `Event.type`: `Role`.
pub const ROLE_UPDATED: &str = "access.role_updated";
/// `Event.type`: [`RoleDeleted`].
pub const ROLE_DELETED: &str = "access.role_deleted";
/// `Event.type`: [`MemberRoles`] (a role was added).
pub const ROLE_ASSIGNED: &str = "access.role_assigned";
/// `Event.type`: [`MemberRoles`] (roles were only taken away).
pub const ROLE_UNASSIGNED: &str = "access.role_unassigned";
/// `Event.type`: [`WorkspaceGrant`].
pub const GRANT_SET: &str = "access.grant_set";
/// `Event.type`: [`WorkspaceGrant`].
pub const GRANT_REMOVED: &str = "access.grant_removed";

/// `Role` as the reply's `Any`.
pub const ROLE_TYPE: &str = "type.googleapis.com/kizuna.access.v1.Role";
/// [`RoleDeleted`] as the reply's `Any`.
pub const ROLE_DELETED_TYPE: &str = "type.googleapis.com/kizuna.access.v1.RoleDeleted";
/// [`MemberRoles`] as the reply's `Any`.
pub const MEMBER_ROLES_TYPE: &str = "type.googleapis.com/kizuna.access.v1.MemberRoles";
/// [`WorkspaceGrant`] as the reply's `Any`.
pub const WORKSPACE_GRANT_TYPE: &str = "type.googleapis.com/kizuna.access.v1.WorkspaceGrant";

/// The longest role name, in characters.
pub const ROLE_NAME_MAX: usize = 64;
/// The most roles a workspace has, the base role included.
pub const ROLES_MAX: usize = 250;
/// The most roles one member holds.
pub const HELD_MAX: usize = 50;
/// The furthest end a role, a grant or a share may have, in days.
pub const UNTIL_MAX_DAYS: i64 = 366;
/// [`UNTIL_MAX_DAYS`] in milliseconds.
pub const UNTIL_MAX_MS: i64 = UNTIL_MAX_DAYS * 24 * 3_600_000;
/// The caller's position when they own the workspace (above every role).
pub const OWNER_POSITION: i32 = i32::MAX;

/// Without `manage_roles`.
pub const NO_MANAGE_ROLES: &str = "You need Manage roles to change roles.";
/// A role at or above the caller's own.
pub const ROLE_ABOVE: &str = "You can only change roles below your own.";
/// Someone at or above the caller.
pub const PERSON_ABOVE: &str = "You can only change what people below you may do.";
/// Creating a role without a role of one's own to put it under.
pub const NO_ROLE_OF_YOUR_OWN: &str = "You need a role of your own to make roles below it.";
/// The base role is everyone's.
pub const BASE_ROLE_FIXED: &str =
    "Everyone holds the Member role: it keeps its name and place, and can't be given or deleted.";
/// A role that isn't there (or isn't the workspace's).
pub const NO_SUCH_ROLE: &str = "That role isn't there any more.";
/// An empty name, or past [`ROLE_NAME_MAX`].
pub const BAD_ROLE_NAME: &str = "A role name is 1 to 64 characters.";
/// Not `0xRRGGBB`.
pub const BAD_COLOUR: &str = "A colour is 0xRRGGBB.";
/// Past [`ROLES_MAX`].
pub const TOO_MANY_ROLES: &str = "A workspace has at most 250 roles.";
/// Past [`HELD_MAX`], or a role named twice.
pub const BAD_HELD: &str = "Give each role once, at most 50.";
/// A reorder that doesn't name every role but the base role once.
pub const BAD_ORDER: &str = "Give every role but Member, once each, most senior first.";
/// A name that isn't a capability.
pub const UNKNOWN_CAPABILITY: &str = "That isn't something a role can be allowed.";
/// Sharing a capability the caller doesn't have.
pub const NOT_YOURS_TO_SHARE: &str = "You can only share what you can do yourself.";
/// Neither or both of a role and a person.
pub const ROLE_OR_PERSON: &str = "Choose a role or a person.";
/// An end that has passed, or past [`UNTIL_MAX_DAYS`].
pub const BAD_UNTIL: &str = "Choose an end in the future, at most a year away.";
/// Someone who isn't a member of the workspace.
pub const NOT_A_MEMBER_THERE: &str = "Only members of the workspace can be given roles or grants.";

/// A role name as kept: trimmed, one line, 1 to [`ROLE_NAME_MAX`].
///
/// # Errors
/// [`BAD_ROLE_NAME`], or what [`line`] refuses.
pub fn role_name(raw: &str) -> Result<String, &'static str> {
    let name = line(raw, ROLE_NAME_MAX, BAD_ROLE_NAME)?;
    if name.is_empty() {
        return Err(BAD_ROLE_NAME);
    }
    Ok(name)
}

/// A colour as kept.
///
/// # Errors
/// [`BAD_COLOUR`] outside `0..=0xFFFFFF`.
pub fn colour(raw: i32) -> Result<i32, &'static str> {
    if (0..=0x00FF_FFFF).contains(&raw) {
        Ok(raw)
    } else {
        Err(BAD_COLOUR)
    }
}

/// An end as kept: `None` for good (0), else in the future and at most
/// [`UNTIL_MAX_DAYS`] from `now_ms`.
///
/// # Errors
/// [`BAD_UNTIL`].
pub fn until(raw_ms: i64, now_ms: i64) -> Result<Option<i64>, &'static str> {
    match raw_ms {
        0 => Ok(None),
        ms if ms > now_ms && ms - now_ms <= UNTIL_MAX_MS => Ok(Some(ms)),
        _ => Err(BAD_UNTIL),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_name_is_one_trimmed_line_of_1_to_64() {
        assert_eq!(
            role_name("  Release manager "),
            Ok("Release manager".into())
        );
        assert_eq!(role_name("   "), Err(BAD_ROLE_NAME));
        assert_eq!(
            role_name(&"a".repeat(ROLE_NAME_MAX + 1)),
            Err(BAD_ROLE_NAME)
        );
        assert!(role_name("two\nlines").is_err());
    }

    #[test]
    fn a_colour_is_rgb() {
        assert_eq!(colour(0x00E5_484D), Ok(0x00E5_484D));
        assert_eq!(colour(-1), Err(BAD_COLOUR));
        assert_eq!(colour(0x0100_0000), Err(BAD_COLOUR));
    }

    #[test]
    fn an_end_is_ahead_and_within_a_year() {
        let now = 1_000_000;
        assert_eq!(until(0, now), Ok(None));
        assert_eq!(until(now + 1, now), Ok(Some(now + 1)));
        assert_eq!(until(now, now), Err(BAD_UNTIL));
        assert_eq!(until(now + UNTIL_MAX_MS + 1, now), Err(BAD_UNTIL));
    }
}
