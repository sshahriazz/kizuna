//! What the screen does for a press on a row's part (`rows::Act`), and the intents it hands
//! the engine.

use gpui::{Bounds, Context, Pixels, SharedString, Window};
use kizuna_client_view::channel::{ChannelRow, Retry, RowKey};
use kizuna_session::{Intent, MessageId, MessagingIntent};
use kizuna_ui_kit::emoji::{EmojiPicker, Opener, PickerEvent};
use kizuna_ui_kit::overlay::{Kind, Side};

use crate::rows::Act;
use crate::screen::{ChannelEvent, ChannelScreen};

impl ChannelScreen {
    /// Hands the engine `intent`.
    pub(crate) fn intent(&self, intent: Intent, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }

    /// What a press on a row's part asked.
    pub(crate) fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let channel = self.channel;
        match act {
            Act::JumpTo(message) => self.jump_to(message, cx),
            Act::RetryOlder => self.intent(Retry::Older.intent(channel), cx),
            Act::Retry(local) => self.intent(Intent::RetryMessage { local }, cx),
            Act::Discard(local) => self.intent(Intent::DiscardMessage { local }, cx),
            Act::React {
                message,
                emoji,
                add,
            } => self.react(message, &emoji, add, cx),
            Act::Pick(message, at) => self.pick(message, at, window, cx),
            Act::Profile(person, at) => cx.emit(ChannelEvent::Profile { person, at }),
            Act::OpenThread { thread, root } => self.open_thread(thread, root, cx),
            Act::Quick(message, at) => self.quick(message, at, window, cx),
            Act::Reply(message) => self.reply(message, cx),
            Act::Thread(message) => self.reply_in_thread(message, cx),
            Act::Edit(message) => self.edit(message, cx),
            Act::More(message, at) => self.more(message, at, window, cx),
            Act::Pin(message) => self.pin(message, cx),
            Act::Delete(message) => self.ask_delete(message, window, cx),
            Act::Failed(local, retry, at) => self.open_failed(local, retry, at, window, cx),
            Act::Hold(key, over) => self.hold(key, over, cx),
            Act::WhoReacted {
                message,
                emoji,
                count,
            } => self.who_reacted(message, emoji, count, cx),
        }
    }

    /// Adds your reaction with `emoji` to `message`, as a pick in the emoji picker does: its
    /// chip pops when it shows as yours.
    pub fn add_reaction(&mut self, message: MessageId, emoji: &str, cx: &mut Context<Self>) {
        self.react(message, emoji, true, cx);
    }

    /// The key of `message`'s row among the loaded ones (yours keeps the key it was sent with).
    pub(crate) fn key_of(&self, message: MessageId) -> RowKey {
        if let Some(root) = self.root_of(message) {
            return root.key;
        }
        let view = self.view.borrow();
        view.model()
            .rows
            .as_slice()
            .iter()
            .find_map(|row| match row {
                ChannelRow::Message(m) if m.id == Some(message) => Some(m.key),
                _ => None,
            })
            .unwrap_or(RowKey::Message(message))
    }

    /// Your reaction with `emoji` on `message`, added or taken back. An add pops its chip when
    /// it shows as yours (§7.3 rows 52–54).
    pub(crate) fn react(&self, message: MessageId, emoji: &str, add: bool, cx: &mut Context<Self>) {
        if add {
            let key = self.key_of(message);
            self.views
                .borrow()
                .you_reacted(key, SharedString::from(emoji.to_owned()), cx);
        }
        let react = MessagingIntent::React {
            channel: self.channel_of(message),
            message,
            emoji: emoji.to_owned(),
            add,
        };
        self.intent(Intent::Messaging(react), cx);
    }

    /// Opens the emoji picker by the add chip drawn at `at`; a pick reacts to `message`.
    pub(crate) fn pick(
        &mut self,
        message: MessageId,
        at: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picking = Some(message);
        let picker = self.slot.open(
            Kind::Popover,
            |screen: &mut Self| &mut screen.slot,
            move |window, cx| EmojiPicker::new(Opener::Reaction, at, Side::Below, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe(&picker, |screen, _, event: &PickerEvent, cx| {
            let PickerEvent::Picked { emoji, .. } = event;
            if let Some(message) = screen.picking {
                screen.react(message, emoji, true, cx);
            }
        });
        self.slot.keep(picked);
        cx.notify();
    }

    /// Row `key` stays hovered while the pointer is on its toolbar (`over`); leaving it lets go
    /// (only this row's hold).
    fn hold(&mut self, key: RowKey, over: bool, cx: &mut Context<Self>) {
        if self.hold_root(key, over, cx) {
            return;
        }
        if over {
            let Some(position) = self.position_of(key) else {
                return;
            };
            self.held = Some(key);
            self.list
                .update(cx, |list, cx| list.hold_hover(hold_key(key), position, cx));
        } else {
            self.release(key, cx);
        }
    }

    /// Lets go of row `key`'s hold, if it has it.
    pub(crate) fn release(&mut self, key: RowKey, cx: &mut Context<Self>) {
        if self.held == Some(key) {
            self.held = None;
        }
        self.list
            .update(cx, |list, cx| list.release_hover(hold_key(key), cx));
    }

    /// After a refresh: the held row gone, or left without actions (deleted, now a tombstone),
    /// lets go (a thread's root too) (its toolbar has gone from under the pointer, and nothing would say so).
    pub(crate) fn check_hold(&mut self, cx: &mut Context<Self>) {
        self.check_root_hold(cx);
        let Some(key) = self.held else {
            return;
        };
        let keeps = {
            let view = self.view.borrow();
            let model = view.model();
            model.position(key).is_some_and(|at| {
                matches!(
                    model.rows.as_slice().get(at),
                    Some(ChannelRow::Message(m)) if m.actions && m.id.is_some()
                )
            })
        } || (self.root_in_list()
            && self
                .root_row()
                .is_some_and(|m| m.key == key && m.actions && m.id.is_some()));
        if !keeps {
            self.release(key, cx);
        }
    }

    /// Where the row known by `key` is in the list: a loaded row's place, or the replies' head
    /// for their root once it is the list's first row.
    fn position_of(&self, key: RowKey) -> Option<usize> {
        let at = self.view.borrow().model().position(key);
        match at {
            Some(at) => Some(self.frame.before.get() + at),
            None if self.root_in_list() && self.root_row().is_some_and(|m| m.key == key) => {
                self.head_position()
            }
            None => None,
        }
    }

    /// Brings the row known by `key` into view as the keyboard's place, if it is loaded:
    /// scrolled no further than it needs, or `centred` in the list with what is around it.
    pub(crate) fn show(&self, key: RowKey, centred: bool, cx: &mut Context<Self>) {
        let Some(at) = self.view.borrow().model().position(key) else {
            return;
        };
        let position = self.frame.before.get() + at;
        self.list.update(cx, |list, cx| {
            if centred {
                list.show_centred(position, cx);
            } else {
                list.select(position, cx);
            }
        });
        // The row jumped to shows the jumped-to tint, settling (§7.3 row 22).
        self.views.borrow_mut().jumped(key, cx);
    }

    /// The first page again, after it failed (the screen error's Try again).
    pub(crate) fn retry_latest(&self, cx: &mut Context<Self>) {
        let retry = self
            .view
            .borrow()
            .model()
            .note
            .as_ref()
            .and_then(|n| n.retry)
            .unwrap_or(Retry::Latest);
        self.intent(retry.intent(self.channel), cx);
    }
}

/// The list's key for a row's hold.
fn hold_key(key: RowKey) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}
