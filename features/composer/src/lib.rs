//! The composer (work-list S5; docs/04 §9.3 "Composer", CLIENT-WORK V3.2): the rich editor
//! under a channel's messages, built from the composer's view model
//! (`kizuna_client_view::composer`) and drawn from the kit's composer parts
//! (`kizuna_ui_kit::composer`).
//!
//! - [`ComposerView`]: one per window, showing the open channel's composer. Its height is its
//!   content's: it measures itself as it draws ([`ComposerView::height`]), so the host can keep
//!   it a cached region of that height, and typing in it never redraws the message list.
//! - **Sending** (`send`): Enter sends (Shift-Enter starts a new line; in a list or a code
//!   block Enter keeps the lines), with the tray's files and as a reply in reply mode. The
//!   message shows in the list at once, sending, from the engine's outbox (O4, O7); a refusal
//!   is said over the frame. Slow mode holds Send and counts down; offline, what is sent waits.
//! - **Modes**: reply ([`ComposerView::reply_to`]) and edit ([`ComposerView::edit`]; ↑ in an
//!   empty composer edits your last message, §11.2); Esc leaves either. Edit mode keeps the
//!   draft aside and gives it back after.
//! - **Drafts** (`drafts`): each channel's text is kept as you switch, and synced across your
//!   devices a moment after you stop typing (the engine's `UpdateDraft`, whole snapshots); a
//!   send clears it everywhere.
//! - **Mentions, emoji, files**: `@` lists the people known here; `smile` opens the emoji
//!   picker; `paperclip` picks files to upload, each a tile with its progress, its failure and
//!   Try again, and its `x`.
//! - **Typing**: what you type tells the others you are typing (the engine throttles it).
//! - **A new forum post** (S16): a composer on a forum sends each message as a post's first,
//!   with the title and tags its host reads ([`ComposerView::set_new_post`]); a send taken
//!   tells the host with its local id ([`ComposerEvent::Sent`]), and a title the host refused
//!   sends nothing and tells it so ([`ComposerEvent::PostRefused`]).
//!
//! Not built here yet (F-S5 in docs/CLIENT-WORK.md): `plus` (disabled with its reason),
//! `:` emoji autocomplete, roles, @here and @channel in the picker, the workspace's members
//! (S11), previews made on the device, files dropped or pasted. A DM's composer (S8) has no
//! workspace: it says "Message", naming no one.

mod drafts;
mod files;
mod people;
mod render;
mod send;
mod view;

pub use view::{ComposerEvent, ComposerView, PostOf, WallClock};

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// The composer: its frame, tray, tools and status.
    pub const COMPOSER_VIEW: &str = "composer";
    /// The composer's region and debug selector.
    pub const COMPOSER: &str = "composer";
    /// A thread's composer's (beside the main one: [`crate::ComposerView::set_landmark`]).
    pub const REPLY_COMPOSER: &str = "reply-composer";
    /// A new forum post's (S16), beside the main one.
    pub const POST_COMPOSER: &str = "post-composer";
}
