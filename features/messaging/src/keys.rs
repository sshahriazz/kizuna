//! The message list's keys (docs/04 §11.2 "Message list"): on the keyboard's message, Enter
//! opens its actions (as Shift+F10 and the Menu key do), R replies, T replies in its thread, E
//! edits yours, + reacts (at 20 different reactions it says the limit instead), → moves into its
//! reactions bar, P pins or unpins, Delete (or Backspace) deletes it after asking; Esc goes back
//! to the composer. Each works only while the list itself has focus: a control inside a row
//! (a reaction chip, a link) keeps its own Enter and Space.
//!
//! The hover toolbar's tools name these shortcuts by id ([`REACT`], [`REPLY`], [`THREAD`],
//! [`EDIT`], [`ACTIONS`]), so their tooltips show the keys as bound now.

use gpui::{
    App, Context, Div, Focusable as _, InteractiveElement as _, Pixels, Point, Window, actions,
    point,
};
use kizuna_client_view::channel::{AddReaction, ChannelRow, SendState};
use kizuna_session::MessageId;
use kizuna_ui_kit::prelude::ActiveTheme as _;
use kizuna_ui_kit::shortcuts::{self, Shortcut};
use kizuna_ui_kit::{Dismiss, OpenContextMenu};

use crate::rows::Act;
use crate::screen::{ChannelEvent, ChannelScreen};

actions!(
    messaging,
    [
        /// Open the keyboard's message's actions (Enter in the list).
        MessageActions,
        /// Reply to the message.
        ReplyToMessage,
        /// Reply in the message's thread (opened, or started).
        ReplyInThread,
        /// Edit your message.
        EditMessage,
        /// React to the message (its quick reactions).
        ReactToMessage,
        /// Pin or unpin the message.
        PinMessage,
        /// Delete the message (asks first).
        DeleteMessage,
        /// Into the message's reactions bar.
        IntoReactions
    ]
);

/// The message list's key context.
pub const MESSAGE_LIST: &str = "MessageList";

/// The shortcuts' ids (rebinding, and the toolbar's tooltips).
pub const ACTIONS: &str = "messaging.actions";
pub const REPLY: &str = "messaging.reply";
pub const THREAD: &str = "messaging.thread";
pub const EDIT: &str = "messaging.edit";
pub const REACT: &str = "messaging.react";
pub const PIN: &str = "messaging.pin";
pub const DELETE: &str = "messaging.delete";

/// The message list's shortcuts (the sample's).
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const GROUP: &str = "Messages";
    let list = Some(MESSAGE_LIST);
    vec![
        Shortcut::new::<MessageActions>(ACTIONS, "Open a message's actions", GROUP, "enter", list),
        Shortcut::new::<ReplyToMessage>(REPLY, "Reply", GROUP, "r", list),
        Shortcut::new::<ReplyInThread>(THREAD, "Reply in thread", GROUP, "t", list),
        Shortcut::new::<EditMessage>(EDIT, "Edit your message", GROUP, "e", list),
        Shortcut::new::<ReactToMessage>(REACT, "React", GROUP, "+", list),
        Shortcut::new::<ReactToMessage>("messaging.react-shifted", "React", GROUP, "shift-=", list),
        Shortcut::new::<IntoReactions>(
            "messaging.reactions",
            "Into the message's reactions",
            GROUP,
            "right",
            list,
        ),
        Shortcut::new::<PinMessage>(PIN, "Pin or unpin", GROUP, "p", list),
        Shortcut::new::<DeleteMessage>(DELETE, "Delete the message", GROUP, "delete", list),
        Shortcut::new::<DeleteMessage>(
            "messaging.delete-back",
            "Delete the message",
            GROUP,
            "backspace",
            list,
        ),
    ]
}

/// Registers the message list's shortcuts with the app's and binds them. Call once at
/// startup, after the kit's `init`.
pub fn init(cx: &mut App) {
    shortcuts::register(cx, shortcuts());
    shortcuts::apply(cx);
}

/// The keyboard's message in the list: its id (none for yours on its way), the row's key and
/// where it was drawn.
pub(crate) struct Focused {
    pub message: Option<MessageId>,
    pub local: Option<kizuna_session::LocalId>,
    /// Yours failed to send: whether it may be sent again (not turned down).
    pub failed: Option<bool>,
    /// Its row's key, if it has a reactions bar to go into.
    pub reactions: Option<kizuna_client_view::channel::RowKey>,
    pub at: Point<Pixels>,
    pub bounds: Option<gpui::Bounds<Pixels>>,
}

impl Focused {
    /// Its menu: the actions, or yours that failed.
    fn menu(&self) -> Option<Act> {
        match (self.message, self.local, self.failed) {
            (Some(m), _, _) => Some(Act::More(m, self.at)),
            (None, Some(local), Some(retry)) => Some(Act::Failed(local, retry, self.at)),
            _ => None,
        }
    }
}

impl ChannelScreen {
    /// `list` (the list's region) with the message keys on it.
    pub(crate) fn keyed(&self, list: Div, cx: &mut Context<Self>) -> Div {
        list.key_context(MESSAGE_LIST)
            .on_action(cx.listener(|s, _: &MessageActions, window, cx| {
                s.by_key(window, cx, Focused::menu);
            }))
            .on_action(cx.listener(|s, _: &OpenContextMenu, window, cx| {
                s.by_key(window, cx, Focused::menu);
            }))
            .on_action(cx.listener(|s, _: &ReplyToMessage, window, cx| {
                s.by_key(window, cx, |f| f.message.map(Act::Reply));
            }))
            .on_action(cx.listener(|s, _: &ReplyInThread, window, cx| {
                if s.replies.is_some() {
                    // Threads don't nest.
                    return cx.propagate();
                }
                s.by_key(window, cx, |f| f.message.map(Act::Thread));
            }))
            .on_action(cx.listener(|s, _: &EditMessage, window, cx| {
                s.by_key(window, cx, |f| f.message.map(Act::Edit));
            }))
            .on_action(cx.listener(|s, _: &ReactToMessage, window, cx| {
                s.by_key(window, cx, |f| f.message.map(|m| Act::Quick(m, f.at)));
            }))
            .on_action(cx.listener(|s, _: &PinMessage, window, cx| {
                s.by_key(window, cx, |f| f.message.map(Act::Pin));
            }))
            .on_action(cx.listener(|s, _: &DeleteMessage, window, cx| {
                s.by_key(window, cx, |f| match (f.message, f.local) {
                    (Some(m), _) => Some(Act::Delete(m)),
                    (None, Some(local)) if f.failed.is_some() => Some(Act::Discard(local)),
                    _ => None,
                });
            }))
            .on_action(cx.listener(|s, _: &IntoReactions, window, cx| {
                if !s.list_focused(window, cx) || !s.enter_reactions(window, cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|s, _: &Dismiss, window, cx| {
                let list = s.list.focus_handle(cx);
                if list.is_focused(window) {
                    cx.emit(ChannelEvent::Compose);
                } else if list.contains_focused(window, cx) {
                    // In a row's control (its reactions bar): back to the message.
                    window.focus(&list, cx);
                } else {
                    cx.propagate();
                }
            }))
    }

    /// Whether the list itself has focus (not a control inside a row).
    pub(crate) fn list_focused(&self, window: &Window, cx: &App) -> bool {
        self.list.focus_handle(cx).is_focused(window)
    }

    /// → on the keyboard's message: focus goes into its reactions bar as the row next draws
    /// (false: it has none).
    fn enter_reactions(&mut self, _: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(key) = self.focused(cx).and_then(|f| f.reactions) else {
            return false;
        };
        self.tips.borrow_mut().entering = Some(key);
        self.views.borrow().refresh(key, cx);
        true
    }

    /// Does what `act` makes of the keyboard's message, if the list has focus and has one;
    /// otherwise the key goes on to whatever else wants it.
    fn by_key(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&Focused) -> Option<Act>,
    ) {
        if !self.list_focused(window, cx) {
            return cx.propagate();
        }
        match self.focused(cx).as_ref().and_then(act) {
            Some(act) => self.act(act, window, cx),
            None => cx.propagate(),
        }
    }

    /// The keyboard's message, if it is one. Its menu opens where v1's did: in from the row's
    /// right edge by the menu's width, `space-2` below its top.
    pub(crate) fn focused(&self, cx: &App) -> Option<Focused> {
        let list = self.list.read(cx);
        let ix = list.active()?.checked_sub(self.frame.before.get())?;
        let bounds = list.active_bounds();
        let view = self.view.borrow();
        let ChannelRow::Message(row) = view.model().rows.get(ix)? else {
            return None;
        };
        let theme = cx.theme();
        let at = bounds.map_or_else(Point::default, |b| {
            point(
                b.right() - theme.layout.menu_min_width,
                b.top() + theme.space.s2,
            )
        });
        let failed = match row.state {
            SendState::Failed { .. } => Some(true),
            SendState::Rejected { .. } => Some(false),
            _ => None,
        };
        let reactions = row
            .reactions
            .as_ref()
            .filter(|bar| !bar.chips.is_empty() || bar.add != AddReaction::NotAllowed)
            .map(|_| row.key);
        Some(Focused {
            message: row.id,
            local: row.local,
            failed,
            reactions,
            at,
            bounds,
        })
    }
}
