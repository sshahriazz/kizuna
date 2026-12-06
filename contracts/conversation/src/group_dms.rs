//! Group DMs (slice 9.2): the payloads of
//! `proto/kizuna/conversation/v1/group_dms.proto` (the op table is there)
//! and the rules the apps and the server both check.

use kizuna_contract_envelope::text::line;

pub use super::generated::{AddToGroupDm, DmLeft, DmUpdated, LeaveGroupDm, RenameGroupDm};

/// `Command.type`: [`AddToGroupDm`] → `Dm`.
pub const ADD_TO_GROUP_DM: &str = "conversation.add_to_group_dm";
/// `Command.type`: [`RenameGroupDm`] → `Dm`.
pub const RENAME_GROUP_DM: &str = "conversation.rename_group_dm";
/// `Command.type`: [`LeaveGroupDm`] → `Empty`.
pub const LEAVE_GROUP_DM: &str = "conversation.leave_group_dm";
/// `Event.type`: [`DmUpdated`].
pub const DM_UPDATED: &str = "conversation.dm_updated";
/// `Event.type`: [`DmLeft`].
pub const DM_LEFT: &str = "conversation.dm_left";

/// The most people in a group DM, the caller included.
pub const GROUP_DM_PEOPLE_MAX: usize = 10;
/// The longest group name, in characters.
pub const GROUP_NAME_MAX: usize = 100;

/// Past [`GROUP_DM_PEOPLE_MAX`].
pub const TOO_MANY_PEOPLE: &str = "A group DM holds at most 10 people.";
/// Past [`GROUP_NAME_MAX`].
pub const GROUP_NAME_TOO_LONG: &str = "Keep the name to 100 characters or fewer.";
/// Not a group the caller is in (or none at all: the same answer).
pub const NO_SUCH_DM: &str = "That conversation isn't there any more.";
/// Naming, adding to or leaving a 1:1 DM.
pub const NOT_A_GROUP: &str = "Only a group DM can be named, added to or left.";
/// Nobody to add.
pub const NOBODY_TO_ADD: &str = "Choose someone to add.";

/// A group name as kept: trimmed, one line; empty removes it.
///
/// # Errors
/// [`GROUP_NAME_TOO_LONG`], or what [`line`] refuses.
pub fn group_name(raw: &str) -> Result<String, &'static str> {
    line(raw, GROUP_NAME_MAX, GROUP_NAME_TOO_LONG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_name_is_one_trimmed_line() {
        assert_eq!(group_name("  Launch crew "), Ok("Launch crew".into()));
        assert_eq!(group_name("   "), Ok(String::new()));
        assert_eq!(
            group_name(&"a".repeat(GROUP_NAME_MAX + 1)),
            Err(GROUP_NAME_TOO_LONG)
        );
        assert!(group_name("two\nlines").is_err());
    }
}
