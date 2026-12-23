//! The message list, live (work-list S4; docs/04 §9.6, CLIENT-WORK V3.1): a channel's history
//! on the kit's virtual list, built from the channel's view model (`kizuna_client_view::channel`,
//! S3) and drawn from the kit's message parts (`kizuna_ui_kit::message`).
//!
//! - [`ChannelScreen`]: one channel's messages. The list is a cached region of its own, so a
//!   connection or status update never redraws it; only the rows in view (plus the list's
//!   overdraw) are laid out, and the model holds at most `Window::MAX_ROWS` rows, recentred as
//!   the reader scrolls, so long histories stay fast. Above it the first-unread pill, over its
//!   bottom the jump pill; under it the typing line (its own small view, its height always
//!   kept). Loading shows the skeleton; a failed first page the screen error with Try again; an
//!   empty channel says so.
//! - **Rows** (`rows`): the top row (older loading, older failed with Try again, the start),
//!   day dividers, "New messages", messages (the first of a run with its avatar and name line,
//!   continuations with their time on hover; replies, mentions, reactions with the add chip,
//!   edits, tombstones, code blocks, link cards, the thread summary, yours sending, queued,
//!   failed with Try again and Delete) and system messages. Each row's label is the model's,
//!   so a screen reader hears the whole message on the list's keyboard place; each row is put
//!   together once per change (its words, body lines and ids), not each frame. A row's
//!   controls (the reply quote, body links, reactions as one roving toolbar, Try again and
//!   Delete, a card's title, the code block's Copy) are Tab stops; the author's name is a
//!   link that asks the shell to open their profile ([`ChannelEvent::Profile`]).
//! - **Motion** (S6; docs/04 §7.3 rows 22, 25–30, 51–56 and 61): each row is a view of its own
//!   (`rows::RowViews`, kept by row key, so a row scrolled back never replays), holding its
//!   motion: the fresh tint (or `line-sent` edge) of a message coming in or sent, settling;
//!   "Sending…" after `delay-pending`; the sent check; the failed fill; the jumped-to tint;
//!   reaction chips fading in and out, the pop and the emoji playing once; a jumbo message's
//!   emoji playing once as it comes in. Reduce motion leaves each at its end state.
//! - **New messages** are said politely, throttled (`announce`).
//! - **Read state**: while the channel shows, the engine is told it is being viewed (its "New
//!   messages" divider stays put) and, whenever the list is at the newest message and the
//!   window is in front, that it is read up to it (again as the window comes back).
//! - **Threads** (`thread`, S9): a thread summary pressed asks the host to open its thread
//!   ([`ChannelEvent::OpenThread`]); [`ChannelScreen::replies`] is the screen on a thread's
//!   own channel for the thread panel, its root the list's first row (one item: its plate,
//!   then v1's "N replies" divider as the row's trail), fetched on its own when nothing
//!   loaded has it, with Try again in its place while that failed.
//! - **Time**: the model reads no clock. The host installs a [`Clock`] (the wall clock and the
//!   person's calendar: their time zone and date words); the screen hands the model the minute
//!   and turns it each minute.
//!
//! - **Jumping to a message** (`jump`, S15): a reply's original or a search result
//!   ([`ChannelScreen::jump_to`]): shown where it is if loaded, else once the page around it
//!   comes; its row shows the jumped-to tint, settling (S6's motion, row 22).
//!
//! - **Message actions** (batch 1a; docs/04 §9.6 "Hover toolbar", §9.9, §11.2): the hover
//!   toolbar (`rows::toolbar`) on the message under the pointer or at the keyboard's place in
//!   the focused list; the actions menu (`menu`: the toolbar's More, right-click, Enter,
//!   Shift+F10); the quick reactions; the message keys (`keys`: Enter, R, T, E, +, →, P,
//!   Delete, Esc); what each does (`doing`): reply and edit through the composer
//!   ([`ChannelEvent::Reply`], [`ChannelEvent::Edit`]), a thread opened or started, pin, save,
//!   copy text, view profile, delete after asking. Who reacted (`who`) fills a reaction chip's
//!   tooltip the first time it is wanted. Copy link, Mark unread and Forward show disabled,
//!   coming soon (owner decision D5).
//!
//! Not built here yet: attachments (batch 1b draws them in `rows/attachments.rs`).

mod actions;
mod announce;
mod clock;
mod doing;
mod frame;
mod jump;
pub mod keys;
mod list;
mod menu;
mod root;
mod rows;
mod saved;
mod screen;
mod sync;
mod thread;
mod typing;
mod who;

pub use clock::{Clock, set_clock};
pub use keys::{init, shortcuts};
pub use menu::QUICK;
pub use screen::{ChannelEvent, ChannelScreen};
pub use typing::TypingView;

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// The channel screen's frame: its state, the pills' places, the typing line's place.
    pub const SCREEN_VIEW: &str = "channel";
    /// The message list's frame (the kit's virtual list draws it; the screen counts each row it
    /// lays out, cached or not).
    pub const LIST_VIEW: &str = "message-list";
    /// A row's own view drawn: on its first draw, when what it shows changes, and while it
    /// animates. A row reused from its cache isn't counted.
    pub const ROW_VIEW: &str = "message-row";
    /// A message's send note ("Sending…", queued or failed) while it shows (tests).
    pub const SEND_NOTE: &str = "send-note";
    /// A message showing the jumped-to tint (tests).
    pub const JUMPED_ROW: &str = "jumped-row";
    /// A row the list drew before the model's window reached it (drawn blank at the list's row
    /// estimate): none while the reader scrolls at any speed a frame allows.
    pub const BLANK_ROW: &str = "message-list-blank";
    /// The typing line.
    pub const TYPING_VIEW: &str = "typing";
    /// A thread's replies (S9): its screen and its list, counted apart from the main pane's.
    pub const REPLIES_VIEW: &str = "replies";
    pub const REPLIES_LIST_VIEW: &str = "replies-list";
}
