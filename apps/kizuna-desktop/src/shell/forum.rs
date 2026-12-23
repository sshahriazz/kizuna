//! Forums in the shell (S16): what the main pane asks ([`PaneEvent`]): a post (or any thread)
//! opens in the right panel; New post starts one there. The new post is the right panel's
//! content as a thread is ([`RightContent::NewPost`]): its title and tags, then S5's composer
//! on the forum, which sends the first message with them (features don't depend on each
//! other: the app puts them together). The composer's send goes to the panel, which follows the
//! post until the server has it and then closes, focus back where it was (New post); a refused
//! one stays with Try again, Edit and Discard. A title that breaks its rule sends nothing: the
//! Title field says why. The post shows in the grid as the server makes it. Closed half way, the
//! form comes back as it was (New post again, or ⌘.).

use std::rc::Rc;

use gpui::{AnyView, AppContext as _, Context, Entity, Focusable as _, Subscription, Window};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::composer::{wire, words as composer_words};
use kizuna_client_view::forum::{ForumQuery, Known};
use kizuna_client_view::threads::in_forum;
use kizuna_feature_composer::names::POST_COMPOSER;
use kizuna_feature_composer::{ComposerEvent, ComposerView, WallClock};
use kizuna_feature_forum::{
    ForumEvent, ForumScreen, NewPostEvent, NewPostPanel, PostOf, PostViews,
};
use kizuna_feature_messaging::Clock;
use kizuna_feature_threads::ThreadRef;
use kizuna_session::{ChannelId, Intent, Session, WorkspaceId};
use kizuna_ui_kit::prelude::*;

use super::Shell;
use super::gated::Gated;
use super::main_pane::{MainPane, PaneEvent};
use super::names::DETAILS;
use super::nav::Nav;
use super::opening::Asked;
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
            PaneEvent::OpenNotice(to) => self.open_notice(to, Asked::Inbox, window, cx),
            PaneEvent::PreviewNotice => self.preview_notice(cx),
            PaneEvent::JumpFailed(channel) => self.jump_failed(channel, cx),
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
        let panel = self.new_post_content(forum, workspace, window, cx);
        // Focus goes back to New post as the panel closes, even if it was open already; asked
        // from inside the panel, to where it was to go back to.
        let inside = self.regions.current(window, cx) == Some(DETAILS);
        if self.panes.sizes.right_open && !inside {
            self.before_details = window.focused(cx).map(|h| h.downgrade());
        }
        self.open_right(window, cx);
        let title = panel.read(cx).title().focus_handle(cx);
        window.focus(&title, cx);
    }

    /// A new post in `forum` in the right panel (whether it is open or not): the one it shows
    /// already, or a new form with what was being written there.
    pub(super) fn new_post_content(
        &mut self,
        forum: ChannelId,
        workspace: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<NewPostPanel> {
        let shown = self
            .new_post_panel()
            .filter(|panel| panel.read(cx).forum() == forum);
        if let Some(panel) = shown {
            return panel.clone();
        }
        // The one still drawn as it closes keeps what it has first: this one starts from it.
        self.leave_right(cx);
        let (session, close) = (self.session.clone(), self.details_entry.clone());
        let composer = self.post_composer(cx);
        let host = (session.clone(), self.nav.clone());
        let views = post_views(composer.clone(), host, (workspace, forum));
        let panel =
            cx.new(|cx| NewPostPanel::new(&session, forum, workspace, close, views, window, cx));
        // What the composer says goes to the panel, while it shows: the post sent (the panel
        // follows it until the server has it), or the title refused (the Title field says why).
        let told = panel.downgrade();
        let told = cx.subscribe_in(
            &composer,
            window,
            move |_, _, event: &ComposerEvent, window, cx| {
                let _ = told.update(cx, |panel, cx| match *event {
                    ComposerEvent::Sent(local) => panel.sent(local, window, cx),
                    ComposerEvent::PostRefused(why) => panel.title_refused(why, window, cx),
                });
            },
        );
        let closed = cx.subscribe_in(
            &panel,
            window,
            |shell, _, event: &NewPostEvent, window, cx| match event {
                NewPostEvent::Close | NewPostEvent::Posted => {
                    shell.set_right_open(false, window, cx);
                }
            },
        );
        let content = RightContent::NewPost(panel.clone());
        self.set_right_content(Some((content, Subscription::join(told, closed))), cx);
        panel
    }

    /// The new posts' composer: S5's, one for them all, so the words of a form that closed are
    /// there when it opens again, whether or not the server has the draft yet.
    fn post_composer(&mut self, cx: &mut Context<Self>) -> Entity<ComposerView> {
        if let Some(composer) = &self.post_composer {
            return composer.clone();
        }
        let session = self.session.clone();
        // The message list's clock, so a send's time and the list's agree.
        let wall: WallClock = Rc::new(|cx: &App| Clock::current(cx).now_ms());
        let composer = cx.new(|cx| {
            let mut composer = ComposerView::new(session, cx.focus_handle(), wall, cx);
            // Beside the main pane's: "Start a post", its field "Write your post…".
            composer.set_landmark(composer_words::START_POST, POST_COMPOSER);
            composer
        });
        self.post_composer = Some(composer.clone());
        composer
    }

    /// A post opened from outside its grid (an Inbox card, search): its forum's first page
    /// comes, if nothing of the forum has, so the thread can say its title. (No one post can be
    /// asked for: one further back stays "Post".)
    pub(super) fn learn_post(&self, thread: ThreadRef, cx: &mut Context<Self>) {
        let engine = self.session.read(cx).engine();
        let unknown = thread.root.is_none()
            && in_forum(engine, &thread)
            && engine.forums().post(thread.thread).is_none()
            && engine.forums().query(thread.channel).is_none();
        if unknown {
            let query = ForumQuery::first(thread.channel);
            let ask = Intent::Conversation(ConversationIntent::FetchForumPosts { query });
            self.session.update(cx, |s, cx| {
                s.handle(ask, cx);
            });
        }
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

/// What the shell makes for a new post in `place`: the composer on the forum, sending with what
/// the panel's [`PostOf`] reads.
fn post_views(
    composer: Entity<ComposerView>,
    (session, nav): (Entity<Session>, Entity<Nav>),
    place: (Option<WorkspaceId>, ChannelId),
) -> impl FnOnce(PostOf, &mut Context<NewPostPanel>) -> PostViews {
    move |post_of, cx| {
        composer.update(cx, |composer, cx| {
            composer.set_new_post(Some(post_of));
            composer.open(Some(place), cx);
        });
        let (gone, asked, words) = (
            composer.downgrade(),
            composer.downgrade(),
            composer.downgrade(),
        );
        let engine_of = session.downgrade();
        // The newcomer's rules step in its place until they agree (G26).
        let gated = cx.new(|cx| Gated::new(composer, session, nav, place, cx));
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
            empty: Rc::new(move |cx| {
                asked.upgrade().is_none_or(|composer| {
                    let composer = composer.read(cx);
                    let written = composer.editor().read(cx).editor().plain_text();
                    let files = composer.model().is_some_and(|m| !m.tiles.is_empty());
                    written.trim().is_empty() && !files
                })
            }),
            restore: Rc::new(move |local, cx| {
                let (Some(composer), Some(session)) = (words.upgrade(), engine_of.upgrade()) else {
                    return;
                };
                let written = {
                    let engine = session.read(cx).engine();
                    let known = Known {
                        engine,
                        workspace: place.0,
                    };
                    let sent = engine.messages().outgoing_message(local);
                    sent.map(|sent| wire::fragment(sent.body.form(), &known))
                };
                if let Some(written) = written {
                    let editor = composer.read(cx).editor().clone();
                    // As typed: the forum's draft again.
                    editor.update(cx, |e, cx| {
                        e.update_editor(cx, |e| e.set_fragment(&written));
                    });
                }
            }),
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
            let (session, dialogs) = (self.session.clone(), self.forums.clone());
            let screen = cx.new(|cx| ForumScreen::new(session, dialogs, forum, workspace, cx));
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
