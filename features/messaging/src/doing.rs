//! What a message's actions do (the hover toolbar, its menu, its keys): each looks at what you
//! may do with the message now ([`message_actions`]) and either does it, asks the host (the
//! composer's reply and edit, a profile, a thread), or says politely why it can't.
//!
//! - **Reply** and **Edit** go to the composer ([`ChannelEvent::Reply`], [`ChannelEvent::Edit`]).
//! - **Reply in thread** opens the thread under the message, or starts one and opens it once
//!   the server answers ("Starting a thread…" is said meanwhile).
//! - **Pin**, **Save** and **Delete** (after the alert dialog) go to the engine; **Copy text**
//!   to the clipboard, said as done.

use gpui::{Bounds, Context, IntoElement as _, Pixels, Point, Window, size};
use kizuna_client_view::channel::actions::{
    CANCEL, CANT_DELETE, CANT_EDIT, CANT_PIN, CANT_POST, COPIED, DELETE, DELETE_BODY, DELETE_TITLE,
    MessageActions, STARTING_THREAD, THREAD_FAILED, ThreadOffer, message_actions,
};
use kizuna_client_view::channel::{AddReaction, ChannelRow, MessageRow};
use kizuna_session::{ConversationReply, MessageId, Outcome, Reply};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::clipboard::{self, Clip};
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome as Closing, dialog_action};
use kizuna_ui_kit::text::muted;

use crate::clock::Clock;
use crate::screen::{ChannelEvent, ChannelScreen};

impl ChannelScreen {
    /// The loaded row of `message` (or the thread's root).
    pub(crate) fn row_of(&self, message: MessageId) -> Option<std::sync::Arc<MessageRow>> {
        if let Some(root) = self.root_of(message) {
            return Some(root);
        }
        let view = self.view.borrow();
        view.model()
            .rows
            .as_slice()
            .iter()
            .find_map(|row| match row {
                ChannelRow::Message(m) if m.id == Some(message) => Some(std::sync::Arc::clone(m)),
                _ => None,
            })
    }

    /// What you may do with `message` now (none if it isn't loaded or has no actions).
    pub(crate) fn actions_of(
        &self,
        message: MessageId,
        cx: &Context<Self>,
    ) -> Option<MessageActions> {
        let row = self.row_of(message)?;
        let engine = self.session.read(cx).engine();
        // The thread's root: what you may do in its own channel.
        let root = self.root_of(message).and_then(|_| self.root_args());
        let args = root.as_ref().unwrap_or(&self.args);
        message_actions(engine, args, &row, self.replies.is_some())
    }

    /// The quick reactions (`at`: by the toolbar's tool, or the keyboard's message); at 20
    /// different reactions it says the limit instead (§8.8.5).
    pub(crate) fn quick(
        &mut self,
        message: MessageId,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(actions) = self.actions_of(message, cx) else {
            return;
        };
        match actions.react {
            AddReaction::Offered => self.open_quick(message, at, window, cx),
            AddReaction::Full { why } => self.say(why, cx),
            AddReaction::NotAllowed => {}
        }
    }

    /// A quick reaction picked: yours added, or taken back if it was already yours.
    pub(crate) fn quick_react(&mut self, message: MessageId, emoji: &str, cx: &mut Context<Self>) {
        let mine = self.row_of(message).is_some_and(|row| {
            row.reactions
                .as_ref()
                .is_some_and(|bar| bar.chips.iter().any(|c| c.emoji == emoji && c.mine))
        });
        self.react(message, emoji, !mine, cx);
    }

    /// The actions menu of `message` at `at`.
    pub(crate) fn more(
        &mut self,
        message: MessageId,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.acted_at = at;
        if let Some(actions) = self.actions_of(message, cx) {
            self.open_actions(&actions, at, window, cx);
        }
    }

    /// Reply to `message` in the composer.
    pub(crate) fn reply(&mut self, message: MessageId, cx: &mut Context<Self>) {
        match self.actions_of(message, cx) {
            // A reply in the thread answers its root: the thread's composer, as it is.
            Some(a) if a.reply && self.root_of(message).is_some() => {
                cx.emit(ChannelEvent::Compose);
            }
            Some(a) if a.reply => cx.emit(ChannelEvent::Reply(message)),
            Some(_) => self.say(CANT_POST, cx),
            None => {}
        }
    }

    /// Reply in the thread under `message`: open it, or start one.
    pub(crate) fn reply_in_thread(&mut self, message: MessageId, cx: &mut Context<Self>) {
        let Some(a) = self.actions_of(message, cx) else {
            return;
        };
        match a.thread {
            ThreadOffer::Open(thread) => self.open_thread(thread, message, cx),
            ThreadOffer::Start if !a.reply => self.say(CANT_POST, cx),
            ThreadOffer::Start => {
                if self.starting.is_some() {
                    return;
                }
                let intent = a.thread_intent();
                match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
                    Outcome::Sent(id) => {
                        self.starting = Some((id, message));
                        self.say(STARTING_THREAD, cx);
                    }
                    _ => self.say(THREAD_FAILED, cx),
                }
            }
            ThreadOffer::None => {}
        }
    }

    /// The thread started by command `id` (`reply`: the server's answer, `None`: it failed).
    pub(crate) fn thread_came(
        &mut self,
        id: kizuna_session::CommandId,
        reply: Option<&Reply>,
        cx: &mut Context<Self>,
    ) {
        let Some((_, root)) = self.starting.filter(|(asked, _)| *asked == id) else {
            return;
        };
        self.starting = None;
        match reply {
            Some(Reply::Conversation(ConversationReply::Thread(thread))) => {
                self.open_thread(thread.id, root, cx);
            }
            _ => self.say(THREAD_FAILED, cx),
        }
    }

    /// Edit your `message` in the composer.
    pub(crate) fn edit(&mut self, message: MessageId, cx: &mut Context<Self>) {
        if let Some(a) = self.actions_of(message, cx) {
            match a.edit_refusal() {
                None => cx.emit(ChannelEvent::Edit(message)),
                Some(why) => self.say(why, cx),
            }
        }
    }

    /// The composer couldn't take your message to edit (its words mention a role, @here or a
    /// channel it can't keep): said politely.
    pub fn refused_edit(&mut self, cx: &mut Context<Self>) {
        self.say(CANT_EDIT, cx);
    }

    /// Pin `message`, or unpin it.
    pub(crate) fn pin(&mut self, message: MessageId, cx: &mut Context<Self>) {
        match self.actions_of(message, cx) {
            Some(a) if a.pin => self.intent(a.pin_intent(), cx),
            Some(_) => self.say(CANT_PIN, cx),
            None => {}
        }
    }

    /// Save `message` for later, or take it out of your saved list.
    pub(crate) fn save(&mut self, message: MessageId, cx: &mut Context<Self>) {
        if let Some(a) = self.actions_of(message, cx) {
            let now_ms = Clock::current(cx).now_ms();
            self.intent(a.save_intent(now_ms), cx);
        }
    }

    /// Puts `message`'s words on the clipboard, said as done.
    pub(crate) fn copy(&mut self, message: MessageId, cx: &mut Context<Self>) {
        if let Some(a) = self.actions_of(message, cx) {
            clipboard::write(&Clip::text(a.text), cx);
            self.say(COPIED, cx);
        }
    }

    /// Opens the profile of `message`'s author, by the keyboard's message (or where its menu
    /// opened).
    pub(crate) fn profile_of(
        &mut self,
        message: MessageId,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(a) = self.actions_of(message, cx) else {
            return;
        };
        let at = self
            .focused(cx)
            .filter(|f| f.message == Some(message))
            .and_then(|f| f.bounds)
            .unwrap_or_else(|| Bounds::new(self.acted_at, size(Pixels::ZERO, Pixels::ZERO)));
        cx.emit(ChannelEvent::Profile {
            person: a.author,
            at,
        });
    }

    /// Asks before deleting `message` (an alert dialog, Cancel first and safe).
    pub(crate) fn ask_delete(
        &mut self,
        message: MessageId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(a) = self.actions_of(message, cx) else {
            return;
        };
        if !a.delete {
            return self.say(CANT_DELETE, cx);
        }
        let me = cx.weak_entity();
        let delete = a.delete_intent();
        self.dialog.open(
            Kind::Dialog,
            |s: &mut Self| &mut s.dialog,
            move |_, cx| {
                Dialog::new(DELETE_TITLE, cx)
                    .alert()
                    .body(|_, _| muted(DELETE_BODY).into_any_element())
                    .actions(
                        [
                            dialog_action("message-delete-cancel", CANCEL).safe(),
                            dialog_action("message-delete-confirm", DELETE)
                                .variant(ButtonStyle::Danger)
                                .on_press(move |_, cx| {
                                    let delete = delete.clone();
                                    let _ = me.update(cx, |s, cx| s.intent(delete, cx));
                                    Closing::Close
                                }),
                        ],
                        cx,
                    )
            },
            window,
            cx,
        );
        cx.notify();
    }
}
