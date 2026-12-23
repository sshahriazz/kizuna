//! The main pane's Inbox place (S10): its screen while it is the place, what it asks of the shell
//! (a notification opened where it happened, the preview of one), and the workspace an invite
//! accepted there joined (G27).

use gpui::{AppContext as _, Context};
use kizuna_feature_inbox::{InboxEvent, InboxScreen};

use super::main_pane::{MainPane, PaneEvent};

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
            let opening = cx.subscribe(&screen, move |_, _, event: &InboxEvent, cx| match *event {
                InboxEvent::Open(to) => cx.emit(PaneEvent::OpenNotice(to)),
                InboxEvent::Preview => cx.emit(PaneEvent::PreviewNotice),
                // An invite accepted (G27): the workspace joined opens, focus on its head.
                InboxEvent::Joined(workspace) => {
                    nav.update(cx, |nav, cx| nav.open_workspace(workspace, cx));
                    cx.emit(PaneEvent::Arrived);
                }
            });
            (screen, opening)
        });
    }
}
