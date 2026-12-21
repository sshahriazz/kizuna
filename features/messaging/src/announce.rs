//! New messages said politely (docs/04 §11.3: "Toasts and new messages are announced
//! politely"): one message is said as its row is heard (its author and words), several as the
//! jump pill's words ("3 new messages"). A busy channel doesn't flood: after saying something,
//! the screen waits `delay-toast` and then says what came meanwhile, at once. Once the wait is
//! over with nothing more to say, the live region is taken away, so the same words said again
//! (two "2 new messages" in a row) are a change and heard again.
//!
//! Nothing is said while the person turned "Announce new messages" off (Settings →
//! Accessibility, synced; on unless turned off).
//!
//! **Not in docs/04 yet**: the wait between announcements (`delay-toast`, the toast's own
//! stay, borrowed here).

use std::time::Duration;

use gpui::{
    Context, InteractiveElement as _, IntoElement, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, div,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::list_item::Offer;
use kizuna_ui_kit::press::{Politeness, live};

use crate::screen::ChannelScreen;

/// What the screen has said of new messages, and what waits to be said.
#[derive(Default)]
pub struct Announcer {
    /// What the live region says now (empty: it isn't drawn).
    said: SharedString,
    /// What it said last, kept after the region goes (tests).
    last: SharedString,
    /// What came since: each message's spoken label.
    waiting: Vec<SharedString>,
    /// The wait after the last announcement.
    quiet: Option<Task<()>>,
    /// The messages counted as come while the newest isn't loaded, as last heard.
    pub unseen: usize,
}

impl Announcer {
    /// What it said last (tests).
    #[must_use]
    pub fn last_said(&self) -> &SharedString {
        &self.last
    }

    /// The live region: nothing on screen, heard by screen readers as it changes.
    pub fn region(&self) -> Option<impl IntoElement> {
        (!self.said.is_empty()).then(|| {
            live(
                div()
                    .id("new-messages-said")
                    .role(Role::Status)
                    .aria_label(self.said.clone())
                    .absolute()
                    .size_0(),
                Politeness::Polite,
            )
        })
    }

    /// The words for what waits, taking it.
    fn words(&mut self) -> Option<SharedString> {
        let words = match self.waiting.len() {
            0 => return None,
            1 => self.waiting[0].clone(),
            n => Offer::New(n).name(),
        };
        self.waiting.clear();
        Some(words)
    }
}

impl ChannelScreen {
    /// Messages came, heard as `labels`: said now, or once the wait after the last
    /// announcement is over.
    pub(crate) fn announce(
        &mut self,
        labels: impl IntoIterator<Item = SharedString>,
        cx: &mut Context<Self>,
    ) {
        let prefs = self.session.read(cx).settings().preferences();
        if !kizuna_client_view::settings::accessibility::announce(prefs) {
            return;
        }
        self.announcer.waiting.extend(labels);
        if self.announcer.quiet.is_none() {
            self.say_waiting(cx);
        }
    }

    /// Says `words` politely whatever "Announce new messages" is: what an action did ("Copied
    /// the message's text."), or why it can't.
    pub(crate) fn say(&mut self, words: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.announcer.waiting.push(words.into());
        if self.announcer.quiet.is_none() {
            self.say_waiting(cx);
        }
    }

    /// Says what waits (if anything), then waits before saying more.
    fn say_waiting(&mut self, cx: &mut Context<Self>) {
        let Some(words) = self.announcer.words() else {
            self.announcer.quiet = None;
            if !self.announcer.said.is_empty() {
                // Spoken: the region goes, so the same words next time are heard.
                self.announcer.said = SharedString::default();
                cx.notify();
            }
            return;
        };
        self.announcer.said = words.clone();
        self.announcer.last = words;
        cx.notify();
        let wait: Duration = cx.theme().motion.delay.toast;
        self.announcer.quiet = Some(cx.spawn(async move |screen, cx| {
            cx.background_executor().timer(wait).await;
            let _ = screen.update(cx, |screen, cx| screen.say_waiting(cx));
        }));
    }
}
