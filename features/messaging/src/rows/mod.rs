//! The list's rows: each of the model's rows (`ChannelRow`) as the kit's message parts, with the
//! label screen readers hear for it (the model's) and, for the first of a run, the run gap
//! above it (`space-message-group`, outside its plate). Each row is put together once
//! ([`RowCache`]) and drawn from that, in a cached view of its own ([`RowViews`]) that keeps its
//! motion (`motion`). A message hovered, or the keyboard's place in the focused list, shows the
//! hover toolbar (`toolbar`).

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
mod toolbar;
mod view;
mod views;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, EntityId, IntoElement as _, Pixels, Point, SharedString, WeakEntity,
    Window,
};
use kizuna_client_view::channel::RowKey;
use kizuna_session::{ChannelId, LocalId, MessageId, PersonId};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::message::{OnPick, OnPress};

use cache::Prepared;
pub use cache::RowCache;
use motion::RowMotion;
pub use other::divider_row;
pub use views::RowViews;

use crate::screen::ChannelScreen;
use crate::who::Tips;

/// What a row's parts do when pressed: each goes to the screen, which owns the list and talks
/// to the session.
#[derive(Clone)]
pub struct Acts {
    screen: WeakEntity<ChannelScreen>,
    /// A look after this frame is already asked for.
    asked: Rc<Cell<bool>>,
    /// The rows are a thread's (its root and replies): threads don't nest, so the hover
    /// toolbar has no Reply in thread.
    pub in_thread: bool,
    /// Who reacted, as the screen knows it, and the row whose reactions bar takes focus.
    pub tips: Rc<RefCell<Tips>>,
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
    /// The quick reactions for message `.0`, at `.1` (the hover toolbar's `add-reaction`).
    Quick(MessageId, Point<Pixels>),
    /// Reply to message `.0`: the composer's reply mode.
    Reply(MessageId),
    /// Reply in a thread under message `.0`: opened, or started then opened.
    Thread(MessageId),
    /// Edit your message `.0` in the composer.
    Edit(MessageId),
    /// The actions menu of message `.0`, at `.1` (the hover toolbar's `dots`, right-click).
    More(MessageId, Point<Pixels>),
    /// Pin message `.0`, or unpin it (P).
    Pin(MessageId),
    /// Delete message `.0`, asking first (Delete).
    Delete(MessageId),
    /// The menu of yours that failed to send (`.0`; `.1`: it may be sent again), at `.2`.
    Failed(LocalId, bool, Point<Pixels>),
    /// The pointer came onto (`true`) or left the hover toolbar of row `.0`, drawn over the
    /// row above: the row stays hovered meanwhile.
    Hold(RowKey, bool),
    /// A reaction chip's tooltip is wanted: who reacted with `emoji` to `message` (`count` of
    /// them now), fetched the first time.
    WhoReacted {
        message: MessageId,
        emoji: SharedString,
        count: u32,
    },
}

impl Acts {
    /// The acts of `screen`'s rows (`in_thread`: a thread's), reading `tips` as they draw.
    pub fn new(
        screen: WeakEntity<ChannelScreen>,
        in_thread: bool,
        tips: Rc<RefCell<Tips>>,
    ) -> Self {
        Self {
            screen,
            asked: Rc::default(),
            in_thread,
            tips,
        }
    }

    /// The screen the rows are on.
    #[must_use]
    pub fn screen(&self) -> EntityId {
        self.screen.entity_id()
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
