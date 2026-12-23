//! Search in the shell (S15, `kizuna_feature_search`): the quick switcher (⌘K) and the search
//! overlay (⌘F, the sidebar's field trigger), kept in one host answering the feature's actions
//! anywhere in the window, and where they go.
//!
//! - **A channel** opens in its workspace; **a DM** opens with no workspace's.
//! - **A search result** opens its channel (or DM) and the message list shows the message in
//!   context, centred and marked ([`MainPane::jump`](super::main_pane::MainPane::jump)), as
//!   [`super::opening`] says; a thread's reply opens its thread too (G109, S21).

use std::rc::Rc;

use gpui::{AppContext as _, Context, Entity, FocusHandle, Subscription, Window};
use kizuna_feature_inbox::Target;
use kizuna_feature_search::{Here, SearchEvent, SearchHost};
use kizuna_session::{ChannelId, MessageId, Session};

use super::Shell;
use super::main_pane::MainPane;
use super::nav::{Nav, Place};

/// The search host on `session`, the open workspace `nav`'s; a closing overlay whose opener is
/// gone gives focus to `fallback`.
pub(super) fn host(
    session: Entity<Session>,
    nav: &Entity<Nav>,
    fallback: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> (Entity<SearchHost>, Subscription) {
    kizuna_feature_search::init(cx);
    let nav = nav.downgrade();
    let here: Here = Rc::new(move |cx| nav.upgrade().and_then(|n| n.read(cx).workspace()));
    let host = cx.new(|cx| SearchHost::new(session, here, fallback, cx));
    let went = cx.subscribe_in(&host, window, |shell, _, event, window, cx| {
        shell.searched(*event, window, cx);
    });
    (host, went)
}

impl Shell {
    /// Goes where the switcher or a search result says.
    fn searched(&mut self, event: SearchEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SearchEvent::Channel { workspace, channel } => {
                let target = Target::Channel { workspace, channel };
                self.nav.update(cx, |nav, cx| nav.open_target(target, cx));
            }
            SearchEvent::Dm(channel) => {
                self.nav
                    .update(cx, |nav, cx| nav.open(Place::Dm(channel), cx));
            }
            SearchEvent::Jump(jump) => self.open_result(jump, window, cx),
        }
    }
}

impl MainPane {
    /// Shows `message` of `channel` in context and marks it, once `channel`'s screen is up (now,
    /// if it is). The place is the caller's to open.
    pub fn jump(&mut self, channel: ChannelId, message: MessageId, cx: &mut Context<Self>) {
        self.jump = Some((channel, message));
        self.land(cx);
    }

    /// The jump waiting for the screen open now, handed to it.
    pub(super) fn land(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.channel().cloned() else {
            return;
        };
        let open = screen.read(cx).channel();
        if let Some((_, message)) = self.jump.take_if(|(channel, _)| *channel == open) {
            screen.update(cx, |s, cx| s.jump_to(message, cx));
        }
    }
}
