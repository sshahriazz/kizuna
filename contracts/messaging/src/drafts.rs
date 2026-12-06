//! Drafts (slice 6.4): the commands' names, limits and answers. The
//! payloads are in `drafts.proto`.

/// `Command.type`: `UpdateDraft` → `DraftSaved`.
pub const UPDATE_DRAFT: &str = "messaging.update_draft";
/// `Command.type`: `FetchDrafts` → `Drafts`.
pub const FETCH_DRAFTS: &str = "messaging.fetch_drafts";
/// `Command.type`: `FetchDraft` → `Draft`.
pub const FETCH_DRAFT: &str = "messaging.fetch_draft";
/// `Event.type`: `DraftUpdated`.
pub const DRAFT_UPDATED: &str = "messaging.draft_updated";
/// `DraftSaved` as the reply's `Any`.
pub const DRAFT_SAVED_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.DraftSaved";
/// `Drafts` as the reply's `Any`.
pub const DRAFTS_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Drafts";
/// `Draft` as the reply's `Any`.
pub const DRAFT_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.Draft";

/// The largest update (or snapshot), in bytes.
pub const DRAFT_UPDATE_MAX: usize = 64 * 1024;
/// The most a draft may hold, its updates together, in bytes (sealed);
/// past it an update is refused ([`DRAFT_FULL`]) until the app compacts.
pub const DRAFT_BYTES_MAX: i64 = 256 * 1024;
/// More updates held than this: the reply asks the app to compact.
pub const DRAFT_COMPACT_AFTER: i32 = 64;
/// The most drafts [`FETCH_DRAFTS`] lists.
pub const DRAFTS_MAX: i64 = 500;

/// The draft holds too much: send a snapshot replacing what you have seen.
pub const DRAFT_FULL: &str = "This draft is too big to save. Try shortening it.";
/// Without see in the conversation (or no such conversation).
pub const CANNOT_DRAFT: &str = "You can't write in this conversation.";
