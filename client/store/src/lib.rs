//! The client's stores: workspaces, channels, DMs, threads and forums,
//! messages, pins, who is typing, read state and notifications, people and
//! their presence, the person's sessions, preferences, layout, saved and
//! scheduled messages, drafts and the invites to them, the held messages
//! moderators review, access (roles, permissions, moderation, screening),
//! the audit log and the person's data requests, as the server last said
//! them (ADR 038).
//!
//! - **Plain Rust:** no GPUI and no clock reads; time comes from the
//!   caller.
//! - **Changed only by their caller:** each store keeps what the server
//!   last said and changes only when its caller tells it what was asked,
//!   answered or pushed (`asked`, `replied`, `pushed`), and hands back what
//!   to send next (`take_*`).
//! - **Driven** by the engine (`kizuna-client-engine`; docs/CLIENT-WORK.md,
//!   C1.1 and C1.2), which owns them.

mod access_store;
mod audit_log;
mod channel_files;
mod channel_store;
mod data_requests;
mod dm_store;
mod downloads;
mod draft_store;
mod file_saves;
mod forum_store;
mod held_store;
mod invitations;
mod layout_store;
mod message_store;
mod notification_store;
mod people_store;
mod pin_store;
mod presences;
mod read_state_store;
mod recent_searches;
mod saved_marks;
mod saved_store;
mod scheduled_store;
mod sessions;
mod settings;
mod thread_lookup;
mod thread_store;
mod typing_store;
mod uploads;
mod workspaces;

pub use access_store::{Access, Fetch, MEMBERS, MemberListGroup, member_list_groups};
pub use audit_log::AuditLog;
pub use channel_files::ChannelFiles;
pub use channel_store::Channels;
pub use data_requests::{DataRequests, ExportDownload};
pub use dm_store::Dms;
pub use downloads::Downloads;
pub use draft_store::Drafts;
pub use file_saves::{
    FileSave, FileSaves, PreviewStep, SaveFailure, SaveState, What as SaveFinished,
};
pub use forum_store::Forums;
pub use held_store::HeldMessages;
pub use invitations::Invitations;
pub use layout_store::Layout;
pub use message_store::{
    Delivery, KEEP, LOCAL_PREFIX, LocalId, MessageChange, MessageKey, Messages, NOT_SENT, Outgoing,
    Page, RECENT, Single, Window,
};
pub use notification_store::{
    AlertContext, Changed as NotificationsChanged, INBOX_MAX, Notifications,
};
pub use people_store::People;
pub use pin_store::Pins;
pub use presences::Presences;
pub use read_state_store::{MARK_AFTER, ReadStates};
pub use recent_searches::{RECENT_SEARCHES_MAX, RecentSearches};
pub use saved_marks::{SavedMark, SavedMarks};
pub use saved_store::Saved;
pub use scheduled_store::Scheduled;
pub use sessions::{DeviceSessions, SessionsAnswer};
pub use settings::Settings;
pub use thread_lookup::{ThreadLookup, ThreadLookups};
pub use thread_store::Threads;
pub use typing_store::{TypingLine, TypingNow};
pub use uploads::{
    BEGINS_MAX, SentFile, Unused, Upload, UploadFor, UploadId, UploadState, UploadStep, Uploads,
};
pub use workspaces::Workspaces;

/// A test's id named `name`: its letters as the id's bytes (zeros after),
/// so ids read as names, order as names do, and different names differ.
/// A name over 16 bytes is refused, never cut (two would be one id).
#[cfg(test)]
fn test_id<T>(name: &str) -> kizuna_client_core::backend::Id<T> {
    assert!(
        name.len() <= 16,
        "a test id's name is at most 16 bytes: {name:?}"
    );
    let mut bytes = [0; 16];
    for (byte, letter) in bytes.iter_mut().zip(name.bytes()) {
        *byte = letter;
    }
    kizuna_client_core::backend::Id::from_bytes(bytes)
}
