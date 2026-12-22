//! Forums in the shell (S16): what the main pane asks ([`PaneEvent`]): a post (or any thread)
//! opens in the right panel; New post starts one there. The new post is the right panel's
//! content as a thread is ([`RightContent::NewPost`]): its title and tags, then S5's composer
//! on the forum, which sends the first message with them (features don't depend on each
//! other: the app puts them together). The composer's send goes to the panel, which follows the
//! post until the server has it and then closes, focus back where it was (New post); a refused
//! one stays with Try again and Discard. A title that breaks its rule sends nothing: the Title
//! field says why. The post shows in the grid as the server makes it.

use std::rc::Rc;

use gpui::{AnyView, AppContext as _, Context, Entity, Focusable as _, Window};
use kizuna_client_view::composer::words as composer_words;
use kizuna_feature_composer::names::POST_COMPOSER;
use kizuna_feature_composer::{ComposerEvent, ComposerView, WallClock};
use kizuna_feature_forum::{
    ForumEvent, ForumScreen, NewPostEvent, NewPostPanel, PostOf, PostViews,
};
use kizuna_feature_messaging::Clock;
use kizuna_session::{ChannelId, WorkspaceId};
use kizuna_ui_kit::prelude::*;

use super::Shell;
use super::gated::{Gated, composer_of};
use super::main_pane::{MainPane, PaneEvent};
use super::people::RightContent;

impl Shell {
    /// The main pane asked for something.
    pub(super) fn pane_asked(
        &mut self,
        event: PaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PaneEvent::OpenThread(thread) => self.open_thread(thread, window, cx),
            PaneEvent::Channels(asked) => self.channels_asked(asked, window, cx),
            PaneEvent::NewPost { forum, workspace } => {
                self.new_post(forum, workspace, window, cx);
            }
            PaneEvent::Message(ask) => {
                let screen = self.channel_screen(cx);
                let asked = (&self.composer, &self.rules.view);
                super::message_asks::ask_composer(ask, asked, screen, window, cx);
            }
            PaneEvent::Arrived => self.arrived(cx),
        }
    }

    /// A new post in `forum` (of `workspace`) in the right panel, in place of what it showed;
    /// it opens with focus on the Title field. One already started there stays as it is.
    fn new_post(
        &mut self,
        forum: ChannelId,
        workspace: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self
            .new_post_panel()
            .filter(|panel| panel.read(cx).forum() == forum)
            .cloned();
        let panel = shown.unwrap_or_else(|| {
            let (session, close) = (self.session.clone(), self.details_entry.clone());
            let (writing, nav) = (session.clone(), self.nav.clone());
            let views = move |post_of: PostOf, cx: &mut Context<NewPostPanel>| -> PostViews {
                // The message list's clock, so a send's time and the list's agree.
                let wall: WallClock = Rc::new(|cx: &App| Clock::current(cx).now_ms());
                let composer = cx.new(|cx| {
                    let session = writing.clone();
                    let mut composer = ComposerView::new(session, cx.focus_handle(), wall, cx);
                    // Beside the main pane's: "Start a post", its field "Write your post…".
                    composer.set_landmark(composer_words::START_POST, POST_COMPOSER);
                    composer.set_new_post(Some(post_of));
                    composer.open(Some((workspace, forum)), cx);
                    composer
                });
                let gone = composer.downgrade();
                // The newcomer's rules step in its place until they agree (G26).
                let gated = cx.new(|cx| Gated::new(composer, writing, nav, (workspace, forum), cx));
                let back = gated.downgrade();
                PostViews {
                    composer: AnyView::from(gated),
                    // Its draft syncs now (the composer's own quit flush covers quitting).
                    leave: Rc::new(move |cx| {
                        let _ = gone.update(cx, |composer, cx| composer.open(None, cx));
                    }),
                    focus: Rc::new(move |window, cx| {
                        if let Some(gated) = back.upgrade() {
                            Gated::focus_in(&gated, window, cx);
                        }
                    }),
                }
            };
            let panel =
                cx.new(|cx| NewPostPanel::new(&session, forum, workspace, close, views, cx));
            // What the composer says goes to the panel: the post sent (the panel follows it
            // until the server has it), or the title refused (the Title field says why). Both
            // go together, so this lasts as they do.
            if let Some(composer) = composer_of(panel.read(cx).composer(), cx) {
                let told = panel.downgrade();
                cx.subscribe_in(
                    &composer,
                    window,
                    move |_, _, event: &ComposerEvent, window, cx| {
                        let _ = told.update(cx, |panel, cx| match *event {
                            ComposerEvent::Sent(local) => panel.sent(local, window, cx),
                            ComposerEvent::PostRefused(why) => panel.title_refused(why, window, cx),
                        });
                    },
                )
                .detach();
            }
            let closed = cx.subscribe_in(
                &panel,
                window,
                |shell, _, event: &NewPostEvent, window, cx| match event {
                    NewPostEvent::Close | NewPostEvent::Posted => {
                        shell.set_right_open(false, window, cx);
                    }
                },
            );
            self.set_right_content(Some((RightContent::NewPost(panel.clone()), closed)), cx);
            panel
        });
        // Focus goes back to New post as the panel closes, even if it was open already.
        if self.panes.sizes.right_open {
            self.before_details = window.focused(cx).map(|h| h.downgrade());
        }
        self.open_right(window, cx);
        let title = panel.read(cx).title().focus_handle(cx);
        window.focus(&title, cx);
    }

    /// The new post the right panel shows, if it shows one (tests).
    #[must_use]
    pub fn new_post_panel(&self) -> Option<&Entity<NewPostPanel>> {
        match &self.right_content {
            Some((RightContent::NewPost(panel), _)) => Some(panel),
            _ => None,
        }
    }
}

impl MainPane {
    /// The open forum's grid (S16).
    pub fn forum_screen(&self) -> Option<&Entity<ForumScreen>> {
        self.forum.as_ref().map(|(screen, _)| screen)
    }

    /// The forum it shows, if it shows one.
    pub(super) fn forum(&self, cx: &App) -> Option<ChannelId> {
        self.forum
            .as_ref()
            .map(|(screen, _)| screen.read(cx).forum())
    }

    /// Shows `forum`'s grid (of `workspace`), or none; a post pressed opens its thread, New
    /// post asks the shell to start one.
    pub(super) fn mount_forum(
        &mut self,
        forum: Option<ChannelId>,
        workspace: Option<WorkspaceId>,
        cx: &mut Context<Self>,
    ) {
        if self.forum(cx) == forum {
            return;
        }
        self.forum = forum.map(|forum| {
            let session = self.session.clone();
            let screen = cx.new(|cx| ForumScreen::new(session, forum, workspace, cx));
            let asked = cx.subscribe(&screen, move |_, _, event: &ForumEvent, cx| {
                cx.emit(match *event {
                    ForumEvent::Open(thread) => PaneEvent::OpenThread(thread),
                    ForumEvent::NewPost => PaneEvent::NewPost { forum, workspace },
                });
            });
            (screen, asked)
        });
    }
}
