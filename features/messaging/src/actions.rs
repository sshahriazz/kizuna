//! What the screen does for a press on a row's part (`rows::Act`), and the intents it hands
//! the engine.

use gpui::{Bounds, Context, Pixels, Window};
use kizuna_client_view::channel::{Retry, RowKey};
use kizuna_session::{Intent, MessageId, MessagingIntent};
use kizuna_ui_kit::emoji::{EmojiPicker, Opener, PickerEvent};
use kizuna_ui_kit::overlay::{Kind, Side};

use crate::rows::Act;
use crate::screen::ChannelScreen;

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
            Act::JumpTo(message) => self.show(RowKey::Message(message), cx),
            Act::RetryOlder => self.intent(Retry::Older.intent(channel), cx),
            Act::Retry(local) => self.intent(Intent::RetryMessage { local }, cx),
            Act::Discard(local) => self.intent(Intent::DiscardMessage { local }, cx),
            Act::React {
                message,
                emoji,
                add,
            } => self.react(message, &emoji, add, cx),
            Act::Pick(message, at) => self.pick(message, at, window, cx),
        }
    }

    /// Your reaction with `emoji` on `message`, added or taken back.
    fn react(&self, message: MessageId, emoji: &str, add: bool, cx: &mut Context<Self>) {
        let react = MessagingIntent::React {
            channel: self.channel,
            message,
            emoji: emoji.to_owned(),
            add,
        };
        self.intent(Intent::Messaging(react), cx);
    }

    /// Opens the emoji picker by the add chip drawn at `at`; a pick reacts to `message`.
    fn pick(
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

    /// Brings the row known by `key` into view as the keyboard's place, if it is loaded.
    pub(crate) fn show(&self, key: RowKey, cx: &mut Context<Self>) {
        let Some(at) = self.view.borrow().model().position(key) else {
            return;
        };
        let position = self.frame.before.get() + at;
        self.list.update(cx, |list, cx| list.select(position, cx));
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
