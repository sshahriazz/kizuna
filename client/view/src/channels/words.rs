//! The channel screens' words (S14). The create dialog's are the sample's
//! (ui-v1's `overlays.create-channel`), the pins panel's and the details
//! panel's too (`messaging.pins`, `shell-details`).
//!
//! **Not in docs/04 yet:** the browser's, the Saved screen's, the
//! sections' menus and the coming-soon reasons below.

// ── Create ──────────────────────────────────────────────────────────────

pub const CREATE_TITLE: &str = "Create a channel";
/// The create dialog's tab list.
pub const CREATE_TABS: &str = "Create";
pub const TAB_CHANNEL: &str = "Channel";
pub const TAB_CATEGORY: &str = "Category";
pub const CHANNEL_NAME: &str = "Channel name";
pub const NAME_RULES: &str = "Name rules";
pub const RULE_CHARACTERS: &str = "Lowercase letters, digits and hyphens";
pub const RULE_LENGTH: &str = "80 characters or fewer";
pub const RULE_FREE: &str = "Not used by another channel";
pub const NAME_HINT: &str = "People will see it in the sidebar with a #.";
pub const TOPIC: &str = "Topic";
pub const TOPIC_HINT: &str = "Optional: what the channel is for.";
pub const KIND: &str = "Type";
/// What each type is for (the sample's words).
pub const TEXT_ABOUT: &str = "Messages, threads and files. The usual kind.";
pub const FORUM_ABOUT: &str = "One post per topic, shown as cards with tags.";
pub const ANNOUNCEMENT_ABOUT: &str = "Only admins and moderators post; everyone reads and reacts.";
/// An announcement channel with Private on: its managers post (whoever makes it, and those who
/// manage every channel), and nobody else until its access list says so.
pub const ANNOUNCEMENT_PRIVATE: &str =
    "Only you and admins post; the people you add read and react.";
pub const CATEGORY: &str = "Category";
pub const NO_CATEGORY: &str = "No category";
pub const PRIVATE: &str = "Private channel";
pub const PRIVATE_HINT: &str = "Only you and the people you add can see it.";
pub const PUBLIC_HINT: &str = "Everyone in the workspace can find and join it.";
pub const CATEGORY_NAME: &str = "Category name";
pub const CATEGORY_HINT: &str = "Categories group channels for everyone in the workspace.";
pub const CREATE: &str = "Create";
pub const CANCEL: &str = "Cancel";
pub const SAVE: &str = "Save";

// ── Browse ──────────────────────────────────────────────────────────────

pub const BROWSE: &str = "Browse channels";
pub const BROWSE_SEARCH: &str = "Search channels";
pub const BROWSE_LIST: &str = "Channels you can join";
pub const BROWSE_LOADING: &str = "Loading channels…";
pub const BROWSE_FAILED: &str = "Couldn't load channels";
pub const BROWSE_NONE: &str = "No channels to show yet.";
pub const BROWSE_NO_MATCH: &str = "No channels match your search.";

/// Under the browser's rows when it found more channels than it shows.
#[must_use]
pub fn browse_rest(shown: usize, found: usize) -> String {
    format!("The first {shown} of {found} channels. Search to find the others.")
}
pub const JOIN: &str = "Join";
pub const LEAVE: &str = "Leave";
pub const HIDE: &str = "Hide";
pub const SHOW: &str = "Show";
pub const JOINED: &str = "Joined";
pub const HIDDEN: &str = "Hidden";

// ── Details ─────────────────────────────────────────────────────────────

/// The panel's heading and region.
pub const DETAILS: &str = "Channel details";
pub const CLOSE_DETAILS: &str = "Close details";
pub const PRIVATE_CHANNEL: &str = "Private channel";
pub const PUBLIC_CHANNEL: &str = "Public channel";
pub const PRIVATE_ANNOUNCEMENTS: &str = "Private announcement channel";
pub const PUBLIC_ANNOUNCEMENTS: &str = "Public announcement channel";
pub const NO_TOPIC: &str = "No topic yet.";
pub const MEMBERS: &str = "Members";
pub const PINNED: &str = "Pinned messages";
pub const FILES: &str = "Files";
pub const EDIT: &str = "Edit channel";
pub const EDIT_TITLE: &str = "Edit channel";
pub const ARCHIVE: &str = "Archive channel";
pub const ARCHIVE_BODY: &str =
    "It leaves everyone's sidebar. Its messages are kept, but nobody can post in it again.";
pub const LEAVE_CHANNEL: &str = "Leave channel";
pub const LEAVE_PRIVATE_BODY: &str =
    "It's private: you'll need someone in it to add you again to come back.";
pub const HIDE_CHANNEL: &str = "Hide channel";
pub const SHOW_CHANNEL: &str = "Show channel";
pub const DEFAULT_SHOWN: &str = "The default channel stays in everyone's sidebar.";
pub const DETAILS_LOADING: &str = "Loading details…";
pub const DETAILS_FAILED: &str = "Couldn't load the channel's details";
pub const NO_CHANNEL: &str = "Open a channel to see its details.";
pub const ADD_PEOPLE: &str = "Add people";
/// A DM's details: its links and a group's actions.
pub const VIEW_PROFILE: &str = "View full profile";
pub const RENAME_GROUP: &str = "Rename group";
pub const LEAVE_GROUP: &str = "Leave group";
/// A group's people, in its details.
pub const PEOPLE_IN_IT: &str = "People in it";
pub const NOTIFICATIONS: &str = "Notifications";

// ── Pins ────────────────────────────────────────────────────────────────

pub const PINS: &str = "Pinned messages";
pub const CLOSE_PINS: &str = "Close pinned messages";
pub const PINS_LOADING: &str = "Loading pinned messages…";
pub const PINS_FAILED: &str = "Couldn't load pinned messages";
pub const PINS_EMPTY: &str = "No pinned messages";
pub const PINS_HOW: &str = "Pin a message (P, or its menu) to keep it here for everyone.";
pub const UNPIN: &str = "Unpin";

// ── Files ───────────────────────────────────────────────────────────────

pub const CLOSE_FILES: &str = "Close files";
pub const FILES_LOADING: &str = "Loading files…";
pub const FILES_LOADING_MORE: &str = "Loading more files…";
pub const FILES_FAILED: &str = "Couldn't load files";
pub const FILES_MORE_FAILED: &str = "Couldn't load more files.";
pub const FILES_EMPTY: &str = "No files yet";
pub const FILES_HOW: &str = "Images and files shared in this conversation show here.";
/// With a kind chosen, and none of it.
pub const FILES_NONE_OF_KIND: &str = "Nothing of this kind";
pub const FILES_NONE_OF_KIND_HOW: &str = "Choose another kind to see the other files.";
/// The choice of kind, and its choices.
pub const FILES_SHOW: &str = "Show";
pub const FILES_ALL: &str = "All files";
pub const FILES_IMAGES: &str = "Images";
pub const FILES_VIDEOS: &str = "Videos";
pub const FILES_AUDIO: &str = "Audio";
pub const FILES_OTHER: &str = "Documents and other files";

// ── Add people ──────────────────────────────────────────────────────────

/// Under the picker for a private channel: what being added gives.
pub const ADD_PEOPLE_READ: &str =
    "They can read everything already said here. Only people in this workspace can be added.";
/// Creating a private channel: its first people.
pub const FIRST_PEOPLE_HINT: &str = "Optional: you can add more people later.";

// ── Saved ───────────────────────────────────────────────────────────────

pub const SAVED: &str = "Saved";
pub const SAVED_TABS: &str = "Saved items";
/// A saved row's menu, named for its row: "Saved item actions: …".
pub const SAVED_ACTIONS: &str = "Saved item actions";
pub const TAB_SAVED: &str = "Saved";
pub const TAB_COMPLETED: &str = "Completed";
pub const TAB_SCHEDULED: &str = "Scheduled";
pub const SAVED_LOADING: &str = "Loading…";
pub const SAVED_FAILED: &str = "Couldn't load your saved items";
pub const SAVED_EMPTY: &str = "Nothing saved yet.";
pub const SAVED_HOW_SOON: &str = "Saving from a message's actions is coming soon.";
pub const COMPLETED_EMPTY: &str = "Nothing completed yet.";
pub const SCHEDULED_FAILED: &str = "Couldn't load your scheduled messages";
pub const SCHEDULED_EMPTY: &str = "No messages scheduled.";
pub const SCHEDULE_HOW: &str = "Schedule one from the composer's Add menu.";
pub const MARK_DONE: &str = "Mark done";
pub const MARK_OPEN: &str = "Move back to Saved";
pub const REMOVE: &str = "Remove from saved";
pub const REMIND: &str = "Remind me";
pub const NO_REMINDER: &str = "No reminder";
pub const IN_AN_HOUR: &str = "In 1 hour";
pub const TOMORROW: &str = "Tomorrow";
pub const SEND_NOW: &str = "Send now";
pub const SEND_NOW_SOON: &str = "Sending a scheduled message now is coming soon.";
pub const RESCHEDULE: &str = "Reschedule";
pub const DONT_SEND: &str = "Don't send";
pub const LOAD_MORE: &str = "Show more";
pub const NOT_OPENABLE: &str = "This message can't be shown.";

// ── Sections ────────────────────────────────────────────────────────────

pub const CHANNEL_ACTIONS: &str = "Channel actions";
pub const SECTION_ACTIONS: &str = "Section actions";
pub const STAR: &str = "Star";
pub const UNSTAR: &str = "Unstar";
pub const MOVE_TO: &str = "Move to section";
pub const NEW_SECTION: &str = "New section…";
pub const NO_SECTION: &str = "No section";
pub const SECTION_NAME: &str = "Section name";
pub const NEW_SECTION_TITLE: &str = "New section";
pub const RENAME_SECTION: &str = "Rename section…";
pub const RENAME_SECTION_TITLE: &str = "Rename section";
pub const REMOVE_SECTION: &str = "Remove section";
pub const REMOVE_SECTION_BODY: &str =
    "Its channels go back to where they were. Nobody else sees your sections.";
pub const DETAILS_ITEM: &str = "Channel details";
pub const COLLAPSE: &str = "Collapse";
pub const EXPAND: &str = "Expand";

/// "Leave #design?"
#[must_use]
pub fn leave_title(name: &str) -> String {
    format!("Leave #{name}?")
}

/// "Archive #design?"
#[must_use]
pub fn archive_title(name: &str) -> String {
    format!("Archive #{name}?")
}

/// "Remove Projects?"
#[must_use]
pub fn remove_section_title(name: &str) -> String {
    format!("Remove {name}?")
}

/// "Files", or "Files, 12" once all of them are loaded.
#[must_use]
pub fn files_label(all: Option<usize>) -> String {
    match all {
        Some(n) if n > 0 => format!("{FILES}, {n}"),
        _ => FILES.to_owned(),
    }
}

/// "Added Mei Chen.", "Added Mei Chen and Aiko Tanaka.", "Added 3 people.".
#[must_use]
pub fn added(names: &[String]) -> String {
    match names {
        [one] => format!("Added {one}."),
        [one, two] => format!("Added {one} and {two}."),
        many => format!("Added {} people.", many.len()),
    }
}

/// "Pinned messages, 4".
#[must_use]
pub fn pins_label(count: u32) -> String {
    if count == 0 {
        PINS.to_owned()
    } else {
        format!("{PINS}, {count}")
    }
}

/// "1 member", "12 members".
#[must_use]
pub fn members(n: u32) -> String {
    format!("{n} {}", if n == 1 { "member" } else { "members" })
}
