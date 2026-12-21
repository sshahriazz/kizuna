//! Threads, live (work-list S9; docs/04 §9.6 "Thread summary", CLIENT-WORK V4.2, catalog 9.3
//! and 9.4), built from the threads view models (`kizuna_client_view::threads`) and drawn from
//! the kit.
//!
//! - [`ThreadsScreen`]: the threads inbox, the main pane's Threads place (⌘⇧A, the sidebar's
//!   Threads row). The threads you follow as cards, newest activity first: where it is, who
//!   started it and when, its first words, who replied and how many times, and whether it has
//!   new replies. Over them, how many have new replies and Mark all read. ↑ ↓ (Home, End,
//!   type-ahead) move between the cards, Enter or a click opens one in the right panel; nearing
//!   the end loads the next page. Loading shows the skeleton, a failed first page the screen
//!   error with Try again, an empty inbox says how threads get here.
//! - [`ThreadPanel`]: a thread in the right panel, headed "Thread" with where it is and how
//!   many replies it has, Follow thread (a toggle; G107) and Close thread. Its root leading its
//!   replies (v1's "N replies" divider under it, scrolling with them): the replies are the
//!   message list's channel screen on the thread's own channel, which the host makes and hands
//!   in (a feature never depends on another), so they read, react, group and mark read as any
//!   channel does. Under them, S5's composer on the thread's channel (the host's too), then
//!   "Also send to #design", which sends each reply to the thread's channel as well.
//!
//! Starting a thread from a message is the message actions' (Reply in thread, `messaging`).

mod card;
mod clock;
mod inbox;
mod panel;
mod slot;

use gpui::{App, actions};
use kizuna_ui_kit::Shortcut;
use kizuna_ui_kit::shortcuts;

pub use clock::{Clock, set_clock};
pub use inbox::{ThreadsEvent, ThreadsScreen};
pub use kizuna_client_view::threads::ThreadRef;
pub use panel::{AlsoSend, PanelEvent, ThreadPanel, ThreadViews};

actions!(
    threads,
    [
        /// Show the threads inbox (⌘⇧A).
        ShowThreads
    ]
);

/// The threads' shortcut id ([`ShowThreads`]).
pub const SHOW_THREADS: &str = "threads.show";

/// The threads' shortcuts, in the kit's registry (so the shortcut sheet and rebinding know
/// them). docs/04 §11's core set: ⌘⇧A threads.
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    vec![Shortcut::new::<ShowThreads>(
        SHOW_THREADS,
        "Threads",
        "Moving around",
        "secondary-shift-a",
        None,
    )]
}

/// Registers and binds the threads' shortcuts. The host handles [`ShowThreads`] (it knows
/// where the main pane's places are).
pub fn init(cx: &mut App) {
    shortcuts::register(cx, shortcuts());
    shortcuts::apply(cx);
}

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// The threads inbox.
    pub const INBOX_VIEW: &str = "threads";
    /// A thread in the right panel: its header and the composer's place (the replies are the
    /// channel screen's, counted as it counts them).
    pub const PANEL_VIEW: &str = "thread-panel";
}
