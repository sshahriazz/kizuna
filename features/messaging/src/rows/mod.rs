//! The list's rows: each of the model's rows (`ChannelRow`) as the kit's message parts, with the
//! label screen readers hear for it (the model's) and, for the first of a run, the run gap
//! above it (`space-message-group`, outside its plate). Each row is put together once
//! ([`RowCache`]) and drawn from that, in a cached view of its own ([`RowViews`]) that keeps its
//! motion (`motion`).

// attachments (batch 1b)
mod attachments;
mod body;
mod cache;
mod message;
mod motion;
mod other;
mod reactions;
#[cfg(test)]
mod tests;
mod view;
mod views;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, App, Bounds, IntoElement as _, Pixels, SharedString, WeakEntity, Window};
use kizuna_session::{ChannelId, LocalId, MessageId, PersonId};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::message::{OnPick, OnPress};

use cache::Prepared;
pub use cache::RowCache;
use motion::RowMotion;
pub use views::RowViews;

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
    /// Open person `.0`'s profile by their name drawn at `.1`.
    Profile(PersonId, Bounds<Pixels>),
    /// Open the thread under message `root` (its summary pressed).
    OpenThread { thread: ChannelId, root: MessageId },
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

    /// What pressing `person`'s name does: opens their profile by the name.
    pub fn profile(&self, person: PersonId) -> OnPick {
        let acts = self.clone();
        Rc::new(move |at, window, cx| acts.run(Act::Profile(person, at), window, cx))
    }
}

/// What a screen reader hears for the row `prepared`, and the space above it (the run gap
/// before the first of a run, outside its plate).
pub fn meta(prepared: &Prepared, cx: &App) -> (SharedString, Pixels) {
    match prepared {
        Prepared::Top { label, .. } | Prepared::Divider { label, .. } => {
            (label.clone(), Pixels::ZERO)
        }
        Prepared::Message(m) => {
            let space = if m.row.first_in_group {
                cx.theme().space.message_group
            } else {
                Pixels::ZERO
            };
            (m.label.clone(), space)
        }
        Prepared::System(system) => (system.label.clone(), Pixels::ZERO),
    }
}

// attachments (batch 1b): the one slot a message row gives its files, between the body and the
// link cards (docs/04 §9.6 "After the body"). Batch 1b draws them in `rows/attachments.rs`.
/// Message `m`'s attachments, if it has any to draw.
pub fn attachments(
    m: &cache::PreparedMessage,
    acts: &Acts,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    attachments::draw(m, acts, window, cx)
}

/// The row `prepared`, drawn (a message with its `motion` this frame).
pub fn draw(
    prepared: &Prepared,
    acts: &Acts,
    motion: Option<&RowMotion>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    match prepared {
        Prepared::Top { text, failed, .. } => other::top(text, *failed, acts, cx),
        Prepared::Divider { text, strong, .. } => other::divider_row(text, *strong, cx),
        Prepared::Message(message) => message::message(message, acts, motion, window, cx),
        Prepared::System(system) => other::system(system, acts).into_any_element(),
    }
}
