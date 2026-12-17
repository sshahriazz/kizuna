//! The list's rows: each of the model's rows (`ChannelRow`) as the kit's message parts, with the
//! label screen readers hear for it (the model's) and, for the first of a run, the run gap
//! above it (`space-message-group`, outside its plate). Each row is put together once
//! ([`RowCache`]) and drawn from that.

mod body;
mod cache;
mod message;
mod other;
mod reactions;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Bounds, Pixels, SharedString, WeakEntity, Window};
use kizuna_session::{LocalId, MessageId};
use kizuna_ui_kit::message::OnPress;
use kizuna_ui_kit::virtual_list::Row;

use cache::Prepared;
pub use cache::RowCache;

use crate::screen::ChannelScreen;

/// What a row's parts do when pressed: each goes to the screen, which owns the list and talks
/// to the session.
#[derive(Clone)]
pub struct Acts {
    screen: WeakEntity<ChannelScreen>,
    /// A look after this frame is already asked for.
    asked: Rc<Cell<bool>>,
}

/// What a press on a row's part asks the screen.
#[derive(Debug, Clone)]
pub enum Act {
    /// Show message `.0` (a reply's original, a pinned message).
    JumpTo(MessageId),
    /// Load the older page again (the top row's Try again).
    RetryOlder,
    /// Send your failed message again.
    Retry(LocalId),
    /// Delete your failed (or turned down) message.
    Discard(LocalId),
    /// Add (`true`) or take back your reaction.
    React {
        message: MessageId,
        emoji: SharedString,
        add: bool,
    },
    /// Open the emoji picker for message `.0` by the add chip drawn at `.1`.
    Pick(MessageId, Bounds<Pixels>),
}

impl Acts {
    pub fn new(screen: WeakEntity<ChannelScreen>) -> Self {
        Self {
            screen,
            asked: Rc::default(),
        }
    }

    /// Does `act` on the screen, if it is still there.
    pub fn run(&self, act: Act, window: &mut Window, cx: &mut App) {
        // Gone with its channel: nothing to do.
        let _ = self
            .screen
            .update(cx, |screen, cx| screen.act(act, window, cx));
    }

    /// The list drew: once this frame is done (it can't while the list draws from the model),
    /// the screen looks at where the list now is, moving the model's window ahead of the
    /// reader and the first-unread pill. Asked once a frame however many rows drew.
    pub fn after_frame(&self, cx: &mut App) {
        if self.asked.replace(true) {
            return;
        }
        let (screen, asked) = (self.screen.clone(), Rc::clone(&self.asked));
        cx.defer(move |cx| {
            asked.set(false);
            let _ = screen.update(cx, |screen, cx| screen.after_frame(cx));
        });
    }

    /// A press that does `act`.
    pub fn press(&self, act: Act) -> OnPress {
        let acts = self.clone();
        Rc::new(move |window, cx| acts.run(act.clone(), window, cx))
    }
}

/// The row `prepared`, drawn.
pub fn draw(prepared: &Prepared, acts: &Acts, cx: &mut App) -> Row {
    match prepared {
        Prepared::Top {
            text,
            failed,
            label,
        } => other::top(text, *failed, label, acts, cx),
        Prepared::Divider {
            text,
            strong,
            label,
        } => other::divider_row(text, *strong, label, cx),
        Prepared::Message(message) => message::message(message, acts, cx),
        Prepared::System(system) => other::system(system, acts),
    }
}
