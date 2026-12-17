//! The words this crate adds beyond the view models' (`kizuna_client_view::workspaces`, where
//! most of the words live, each marked when docs/04 doesn't have it yet).
//!
//! **Not in docs/04 yet** (S12's wording, for a later copy pass): every constant below except
//! [`INVITE_TITLE`] (§9.9 "invite people").

/// The invite dialog's title (§9.9 "Dialogs in v2: invite people").
pub const INVITE_TITLE: &str = "Invite people";
/// Its safe choice.
pub const CANCEL: &str = "Cancel";
/// Invites by email (§9.9: "invites by email with `mail`"): no server part yet.
pub const BY_EMAIL: &str = "Invite by email";
/// Why it is disabled.
pub const BY_EMAIL_SOON: &str = "Inviting by email is coming soon. Share the link for now.";
/// The link's part of the dialog, and the people's (sections, heard as groups).
pub const LINK_SECTION: &str = "Share a link";
pub const PEOPLE_SECTION: &str = "Invite people on this server";
/// After leaving, for screen readers: "Left Kizuna Core.".
#[must_use]
pub fn left(name: &str) -> String {
    format!("Left {name}.")
}
