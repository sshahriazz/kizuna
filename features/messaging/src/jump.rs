//! Jumping to a message (docs/04 §7.3 row 22): a reply's original, a search result (S15).
//!
//! - **Loaded:** the list brings its row into view as the keyboard's place (S4's jump).
//! - **Not loaded:** the page around it loads in place of the window
//!   (`Intent::JumpToMessage`), and the list goes there once it comes (after the refresh it
//!   brings). Jumping elsewhere, to the present, the reader moving the list or leaving the
//!   channel calls it off; a page that couldn't be loaded is said politely ("Couldn't open
//!   that message.") and the list stays where it was.
//! - **The highlight:** the row shows the jumped-to tint, settling (S6's motion, row 22:
//!   `bg-highlight`; under reduce motion held for a moment), as `ChannelScreen::show`
//!   starts it.

use gpui::{Context, SharedString};
use kizuna_client_view::channel::words;
use kizuna_session::{Intent, MessageId, Page};

use crate::screen::ChannelScreen;

impl ChannelScreen {
    /// Shows `message`: where it is if it is loaded, else once the page around it comes.
    pub fn jump_to(&mut self, message: MessageId, cx: &mut Context<Self>) {
        self.seeking = false;
        if self.land_on(message, cx) {
            self.jumping = None;
            return;
        }
        self.jumping = Some(message);
        let channel = self.channel;
        self.intent(Intent::JumpToMessage { channel, message }, cx);
    }

    /// Whether it is still on the way to a message not loaded (tests).
    #[must_use]
    pub const fn is_jumping(&self) -> bool {
        self.jumping.is_some()
    }

    /// The last message a jump landed on (tests).
    #[must_use]
    pub const fn landed(&self) -> Option<MessageId> {
        self.landed
    }

    /// After each sync (a failed page changes no row): a jump whose page came goes there; one
    /// whose page failed says so.
    pub(crate) fn land(&mut self, cx: &mut Context<Self>) {
        let Some(message) = self.jumping else {
            return;
        };
        if self.land_on(message, cx) {
            self.jumping = None;
            return;
        }
        let failed = self
            .session
            .read(cx)
            .messages()
            .window(self.channel)
            .and_then(|w| w.error())
            .is_some_and(|(page, _)| page == Page::Around(message));
        if failed {
            self.jumping = None;
            self.announce([SharedString::new_static(words::JUMP_FAILED)], cx);
        }
    }

    /// The jump on its way (to a message, or to the first unread) is called off (the reader
    /// moved the list, or the channel left): the store drops its page too, so a late one
    /// doesn't replace the window.
    pub fn stop_jumping(&mut self, cx: &mut Context<Self>) {
        let seeking = std::mem::take(&mut self.seeking);
        if self.jumping.take().is_some() || seeking {
            let channel = self.channel;
            self.intent(Intent::StopJumping { channel }, cx);
        }
    }

    /// Brings `message`'s row into view with the jumped-to tint, if it is loaded; false if
    /// not. (Yours keeps the key it was sent with.)
    fn land_on(&mut self, message: MessageId, cx: &mut Context<Self>) -> bool {
        let key = self.key_of(message);
        if self.view.borrow().model().position(key).is_none() {
            return false;
        }
        self.show(key, cx);
        self.landed = Some(message);
        true
    }
}
