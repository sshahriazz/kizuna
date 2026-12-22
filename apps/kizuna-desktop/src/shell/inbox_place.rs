//! The main pane's Inbox place (S10): its screen while it is the place, opening a notification
//! where it happened (a thread's in the right panel too), and the workspace an invite accepted
//! there joined (G27).

use gpui::{AppContext as _, Context};
use kizuna_feature_inbox::{InboxEvent, InboxScreen};

use super::main_pane::{MainPane, PaneEvent};
use super::right_panel::thread_of;

impl MainPane {
    /// Shows the Inbox (`shown`) or lets it go.
    pub(super) fn inbox(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown == self.inbox.is_some() {
            return;
        }
        self.inbox = shown.then(|| {
            let session = self.session.clone();
            let screen = cx.new(|cx| InboxScreen::new(session, cx));
            let nav = self.nav.clone();
            let opening = cx.subscribe(&screen, move |pane, _, event: &InboxEvent, cx| {
                let target = match *event {
                    InboxEvent::Open(target) => target,
                    // An invite accepted (G27): the workspace joined opens, focus on its head.
                    InboxEvent::Joined(workspace) => {
                        nav.update(cx, |nav, cx| nav.open_workspace(workspace, cx));
                        cx.emit(PaneEvent::Arrived);
                        return;
                    }
                };
                nav.update(cx, |nav, cx| nav.open_target(target, cx));
                // In a thread: the thread too, in the right panel (S9).
                if let Some(thread) = thread_of(target, &pane.session, cx) {
                    cx.emit(PaneEvent::OpenThread(thread));
                }
            });
            (screen, opening)
        });
    }
}
