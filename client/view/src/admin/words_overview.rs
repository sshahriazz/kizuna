//! Overview's words (the sample's `admin.overview`, docs/04 §9.8) and the audit log's export,
//! re-exported by [`super::words`]. The server's own words (a field's rule, who may change
//! what) come from the contract.

// The page's parts.
pub const TILE_MEMBERS: &str = "Members";
pub const TILE_CHANNELS: &str = "Channels";
pub const TILE_MESSAGES: &str = "Messages this week";
pub const NUMBERS: &str = "The workspace in numbers";
pub const MEMBERS_BY_ROLE: &str = "Members by role";
pub const MEMBERS_BY_ROLE_ABOUT: &str = "How many hold each role. Everyone holds the base role.";
pub const ACTIVITY: &str = "Activity over time";
pub const ACTIVITY_SOON: &str = "Messages per day over time are coming soon.";
pub const COLUMN_ROLE: &str = "Role";
pub const COLUMN_MEMBERS: &str = "Members";
pub const TEAM: &str = "Team";
pub const COMMUNITY: &str = "Community";
pub const DETAILS: &str = "Details";

// Its details.
pub const NAME: &str = "Name";
/// An empty name, said under the field (the sample's).
pub const NAME_EMPTY: &str = "Give the workspace a name.";
pub const DESCRIPTION: &str = "Description";
pub const DESCRIPTION_ABOUT: &str = "Shown on invites and, for a public community, in Discover.";
/// The empty description's placeholder (the sample's).
pub const DESCRIPTION_PLACEHOLDER: &str = "What is this workspace for?";
pub const DEFAULT_CHANNEL: &str = "Default channel";
pub const DEFAULT_CHANNEL_ABOUT: &str = "Where new members land.";

// The icon.
pub const ICON: &str = "Icon";
pub const ICON_ABOUT: &str = "Its picture, or its initials on its colour.";
pub const ICON_COLOUR: &str = "Icon colour";
/// No colour chosen: the one picked for it.
pub const DEFAULT_COLOUR: &str = "Default";
pub const UPLOAD_PICTURE: &str = "Upload picture";
pub const CHANGE_PICTURE: &str = "Change picture";
pub const REMOVE_PICTURE: &str = "Remove picture";
/// The file picker's prompt.
pub const CHOOSE_PICTURE: &str = "Choose a picture";
pub const PICTURE_UPLOADING: &str = "Uploading the picture…";
pub const PICTURE_SET: &str = "Picture set.";
pub const PICTURE_REMOVED: &str = "Picture removed.";
pub const PICTURE_FAILED: &str = "The picture didn't upload.";
pub const PICTURE_NOT_USED: &str = "The picture uploaded but couldn't be put on the workspace.";
pub const PICTURE_UNREADABLE: &str =
    "Kizuna can't read this file as a picture. Choose a PNG, JPEG or WebP.";
pub const PICTURE_TOO_SMALL: &str =
    "This picture is too small. Choose one at least 32 pixels across.";
pub const PICTURE_NOT_MADE: &str = "The picture couldn't be prepared on this device.";

/// "Workspace icon: AC on Moss", or with its picture, "Workspace icon: a picture".
#[must_use]
pub fn icon_label(letters: &str, colour: &str, picture: bool) -> String {
    if picture {
        "Workspace icon: a picture".to_owned()
    } else {
        format!("Workspace icon: {letters} on {colour}")
    }
}

// Saving.
pub const CHANGES_SAVED: &str = "Changes saved.";
pub const NOTHING_TO_SAVE: &str = "Nothing has changed yet.";

// The owner.
pub const OWNER: &str = "Owner";
/// Under the owner's name (the sample's).
pub const OWNER_ABOUT: &str = "A person, not a role: the owner can always do everything.";
pub const TRANSFER: &str = "Transfer ownership";
/// The transfer dialog's line, before anyone is picked.
pub const TRANSFER_ABOUT: &str = "Ownership can go only to a member who can manage the workspace.";
/// Why Transfer ownership waits in the dialog.
pub const CHOOSE_OWNER: &str = "Choose who to make the owner.";

/// "Make Ada Lovelace the owner?" (the sample's question).
#[must_use]
pub fn make_owner(name: &str) -> String {
    format!("Make {name} the owner?")
}

/// What it means (the sample's words).
#[must_use]
pub fn owner_means(name: &str) -> String {
    format!(
        "{name} can then do everything here, and only they can hand it on. You keep your roles."
    )
}

pub const FIND_MANAGER: &str = "Find someone who can manage it";
pub const NO_MANAGER_FOUND: &str = "No one found who can manage the workspace. Type a name to look further, or give someone a role that can.";

/// "Ada Lovelace owns the workspace now."
#[must_use]
pub fn transferred(name: &str) -> String {
    format!("{name} owns the workspace now.")
}

// Discover (a community's, its owner's).
pub const LISTING: &str = "Discover";
pub const LISTING_ABOUT: &str =
    "How the community shows in Discover. Only the owner can change these.";
pub const VISIBILITY: &str = "Who can join";
pub const JOIN_PUBLIC: &str = "Public";
pub const JOIN_PRIVATE: &str = "Private";
pub const VISIBILITY_ABOUT: &str =
    "Public: listed in Discover and anyone can join. Private: by invite only.";
pub const LISTING_CATEGORY_ABOUT: &str = "What it is about, to filter by in Discover.";
pub const LISTING_LANGUAGE_ABOUT: &str = "The language people mostly write in.";
/// No category or language given.
pub const NOT_GIVEN: &str = "Not given";

// The audit log's export.
pub const EXPORT: &str = "Export";
pub const EXPORTING: &str = "Exporting…";
pub const EXPORT_FAILED: &str = "The audit log couldn't be saved. Try again.";
/// Said when the page closes while an export runs (the half-made file is removed).
pub const EXPORT_STOPPED: &str = "The audit log export stopped: its page was closed.";
/// The CSV's columns.
pub const CSV_COLUMNS: [&str; 6] = ["Time (UTC)", "Who", "Action", "Target", "Changes", "Reason"];

/// "Exported 128 entries." ("1 entry").
#[must_use]
pub fn exported(entries: usize) -> String {
    if entries == 1 {
        "Exported 1 entry.".to_owned()
    } else {
        format!("Exported {} entries.", super::words::number(entries as u64))
    }
}
