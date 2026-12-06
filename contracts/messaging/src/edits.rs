//! Edit and delete (slice 7.1): the commands' names, limits and answers.
//! The payloads are in `edits.proto`.

/// `Command.type`: `EditMessage` → `Edited`.
pub const EDIT_MESSAGE: &str = "messaging.edit_message";
/// `Command.type`: `DeleteMessage` → `Deleted`.
pub const DELETE_MESSAGE: &str = "messaging.delete_message";
/// `Command.type`: `FetchRevisions` → `Revisions`.
pub const FETCH_REVISIONS: &str = "messaging.fetch_revisions";
/// `Event.type`: `MessageEdited`.
pub const MESSAGE_EDITED: &str = "messaging.message_edited";
/// `Event.type`: `MessageDeleted`.
pub const MESSAGE_DELETED: &str = "messaging.message_deleted";
/// `Edited` as the reply's `Any`.
pub const EDITED_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Edited";
/// `Deleted` as the reply's `Any`.
pub const DELETED_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Deleted";
/// `Revisions` as the reply's `Any`.
pub const REVISIONS_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Revisions";

/// The most revisions one page gives.
pub const REVISIONS_PAGE_MAX: u32 = 50;
/// A page when none is asked for.
pub const REVISIONS_PAGE_DEFAULT: u32 = 20;

/// Someone else's message, a system message, or no post in the channel
/// (or no such channel: the same answer).
pub const CANNOT_EDIT: &str = "You can only edit your own messages.";
/// Someone else's message without manage_messages, or a DM's other
/// person's (or no such channel: the same answer).
pub const CANNOT_DELETE: &str = "You can't delete this message.";
