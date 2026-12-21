//! Which messages are saved, for every row's saved mark and its menu's Save or Remove from saved
//! (docs/04 §9.6 "Marks after the time", §9.9), whether or not the Saved panel was opened: the
//! first channel screen shown after signing in asks for your open saved list, and pages through
//! all of it; saves and unsaves from here, another device or a reminder keep it fresh as they
//! are pushed (the saved store). The server sends no saved flag with a message, so one saved
//! and already done (Completed) shows unmarked until the Completed list is fetched.

use gpui::Context;
use kizuna_session::{Intent, MessagingIntent};

use crate::screen::ChannelScreen;

impl ChannelScreen {
    /// Asks for the saved list's first page if nothing has yet, then its next page while the
    /// open list has more (one fetch at a time; the engine sends none while one is out).
    pub(crate) fn want_saved(&self, cx: &mut Context<Self>) {
        let intent = {
            let engine = self.session.read(cx).engine();
            let saved = engine.saved();
            if engine.me().is_none() {
                None
            } else if !saved.wanted() {
                Some(MessagingIntent::FetchSaved { done: false })
            } else if saved.loaded()
                && !saved.done()
                && !saved.fetching()
                && saved.next_page().is_some()
            {
                Some(MessagingIntent::FetchMoreSaved)
            } else {
                None
            }
        };
        if let Some(intent) = intent {
            self.intent(Intent::Messaging(intent), cx);
        }
    }
}
