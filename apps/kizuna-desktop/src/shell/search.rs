//! Search in the shell (S15, `kizuna_feature_search`): the quick switcher (⌘K) and the search
//! overlay (⌘F, the sidebar's field trigger), kept in one host answering the feature's actions
//! anywhere in the window, and where they go.
//!
//! - **A channel** opens in its workspace; **a DM** opens with no workspace's.
//! - **A search result** opens its channel (or DM) and the message list shows the message in
//!   context, centred and marked ([`MainPane::jump`](super::main_pane::MainPane::jump)). A
//!   thread's reply (a forum post's too) opens its thread in the right panel, shown there the
//!   same way, and the channel's list shows the thread's root (G109).

use std::rc::Rc;

use gpui::{AppContext as _, Context, Entity, FocusHandle, Subscription, Window};
use kizuna_feature_inbox::Target;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_feature_search::{Here, Jump, SearchEvent, SearchHost};
use kizuna_session::{ChannelId, MessageId, Session};

use super::Shell;
use super::main_pane::MainPane;
use super::nav::{Nav, Place};
use super::right_panel::thread_of;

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
            SearchEvent::Jump(jump) => self.jump(jump, window, cx),
        }
    }

    /// Opens a search result's place and shows its message there.
    fn jump(&mut self, jump: Jump, window: &mut Window, cx: &mut Context<Self>) {
        let target = match (jump.thread, jump.workspace) {
            (Some(thread), workspace) => Target::Thread {
                workspace,
                parent: jump.channel,
                thread,
            },
            (None, Some(workspace)) => Target::Channel {
                workspace,
                channel: jump.channel,
            },
            // The host resolves a channel's workspace first (the loaded lists, else the
            // server's details): no workspace is a DM's, listed or not.
            (None, None) => Target::Dm {
                channel: jump.channel,
            },
        };
        self.nav.update(cx, |nav, cx| nav.open_target(target, cx));
        // A reply: its thread in the right panel, and its root in the channel's list.
        let (thread, message) = match thread_of(target, &self.session, cx) {
            Some(thread) => (Some(thread), thread.root),
            None => (None, Some(jump.message)),
        };
        if let Some(message) = message {
            let main = self.column.read(cx).main().clone();
            main.update(cx, |pane, cx| pane.jump(jump.channel, message, cx));
        }
        if let Some(thread) = thread {
            self.open_thread(thread, window, cx);
            self.jump_in_thread(thread.thread, jump.message, cx);
        }
    }

    /// Shows reply `message` of `thread` in the right panel, if it shows that thread.
    fn jump_in_thread(&self, thread: ChannelId, message: MessageId, cx: &mut Context<Self>) {
        let replies = self
            .thread_panel()
            .filter(|panel| panel.read(cx).thread().thread == thread)
            .and_then(|panel| {
                let replies = panel.read(cx).replies().clone();
                replies.downcast::<ChannelScreen>().ok()
            });
        if let Some(replies) = replies {
            replies.update(cx, |screen, cx| screen.jump_to(message, cx));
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
