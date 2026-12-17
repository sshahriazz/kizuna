//! The words this feature draws itself; the models' are in `kizuna_client_view::dms`.
//!
//! **Not in docs/04 yet** (S8's wording, for a later copy pass): every word here but
//! [`CANCEL`], [`CALL`] and [`CALL_SOON`] (docs/04's, as the channel header has them).

/// A dialog's way out without doing anything.
pub const CANCEL: &str = "Cancel";
/// The header's call button, and why it is disabled (docs/04 §9.8).
pub const CALL: &str = "Call";
pub const CALL_SOON: &str = "Voice calls are coming soon.";
/// The header's button and the dialog that renames a group.
pub const RENAME: &str = "Rename group";
/// The rename dialog's field.
pub const GROUP_NAME: &str = "Group name";
/// Under the field: what an empty name does.
pub const GROUP_NAME_HINT: &str = "Leave it empty to name the group after its people.";
/// The rename dialog's primary action.
pub const SAVE: &str = "Save";
/// The header's button and the alert's danger action ("Leave workspace": the verb names the
/// action, docs/04 §9.9).
pub const LEAVE: &str = "Leave group";
/// What leaving does, under the alert's question.
pub const LEAVE_BODY: &str = "You'll stop getting its messages. Someone in it can add you again.";

/// The leave alert's question: "Leave Plans?".
#[must_use]
pub fn leave_title(group: &str) -> String {
    format!("Leave {group}?")
}
/// Go pressed with nobody chosen.
pub const CHOOSE_SOMEONE: &str = "Choose someone to message.";
