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
//! - **Sending later** (`later`): `plus`'s menu schedules the words written, in an hour,
//!   tomorrow or at a time chosen; the field empties once the server has them.
//! - **Modes**: reply ([`ComposerView::reply_to`]) and edit ([`ComposerView::edit`]; ↑ in an
//!   empty composer edits your last message, §11.2, or says why it can't yet); Esc leaves
//!   either. Edit mode keeps the draft aside and gives it back after.
//! - **Drafts** (`drafts`, `earlier`): each channel's text, and the message it replies to, is
//!   kept as you switch, on this device at once and on the server a moment after you stop
//!   typing (whole snapshots); those an earlier run left go then, unless another device's is
//!   newer. A send clears it everywhere.
//! - **Mentions** (`people`): `@` lists the workspace's members (the server finds them), a DM's
//!   people, the roles you may mention, @here and @channel.
//! - **Emoji** (`pickers`): `smile`'s picker, over it; `:` is the editor's own.
//! - **Files** (`files`): picked, dropped on the pane or pasted, each a tile with its progress,
//!   its failure and Try again, and its `x`.
//! - **Typing**: what you type tells the others you are typing (the engine throttles it).
//! - **A new forum post** (S16): a composer on a forum sends each message as a post's first,
//!   with the title and tags its host reads ([`ComposerView::set_new_post`]); a send taken
//!   tells the host with its local id ([`ComposerEvent::Sent`]), and a title the host refused
//!   sends nothing and tells it so ([`ComposerEvent::PostRefused`]).
//!
//! A DM's composer (S8) has no workspace; its placeholder names its people.

mod clock;
mod drafts;
mod earlier;
mod files;
mod later;
mod people;
mod pickers;
mod preparing;
mod render;
mod send;
mod syncing;
mod view;

pub use clock::set_calendar;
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
