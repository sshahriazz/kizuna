//! A thread in the right panel (9.3; the sample's thread pane): headed "Thread" (docs/04
//! §9.5: a pane's title, level 2 under the main pane's) with "#design · 12 replies" after it,
//! Follow thread (a toggle, pressed while you follow it: `bell`, else `bell-off`; G107) and
//! Close thread; under it the root leading the replies (the message list's channel screen on
//! the thread's own channel, which the host makes; drawn thin, its rows the cached parts),
//! then the composer the host mounts (S5's, on the thread's channel; a cached region of the
//! height it drew) and "Also send to #design"
//! ([`crate::slot`]). A forum post (S16) shows the same way, headed by its title, its first
//! message the first in the list (it has no root over it), with no "Also send to".
//!
//! The host gives it the right panel's close-button focus (and names it), so focus lands on
//! Close thread as the panel opens (docs/04 §5). Close thread asks the host to close the panel
//! ([`PanelEvent::Close`]), as ⌘. does; the thread goes with it, and as it goes
//! ([`ThreadPanel::leave`]) the composer's text not synced yet goes at once.

pub use crate::slot::AlsoSend;
use std::rc::Rc;

use gpui::{AnyView, Context, Entity, EventEmitter, FocusHandle};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::threads::{PanelArgs, PanelModel, PostHead, ThreadRef, words};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shell::{TitleKind, pane_header};

use crate::clock::Clock;
use crate::names::PANEL_VIEW;
use crate::slot;

/// The right panel's shortcut in the kit's registry (⌘.): Close thread shows its keys.
const TOGGLE_RIGHT_PANEL: &str = "shell.toggle-right-panel";

/// What the panel asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelEvent {
    /// Close thread was pressed: close the right panel (the thread goes with it).
    Close,
}

/// What the host makes for a thread's panel (the feature crates never depend on one another).
pub struct ThreadViews {
    /// The replies: the message list's channel screen on the thread's channel.
    pub replies: AnyView,
    /// The composer writing to the thread's channel (S5's).
    pub composer: AnyView,
    /// How tall the composer drew last (zero before it has): the panel keeps it a cached
    /// region of that height, so the replies' motion doesn't draw it again.
    pub composer_height: Rc<dyn Fn(&App) -> Pixels>,
    /// Turns the composer's "Also send to" on or off.
    pub also_send: AlsoSend,
    /// The thread stops showing: the composer keeps its text and syncs it now (the pause
    /// in typing it waits for may never come).
    pub leave: Rc<dyn Fn(&mut App)>,
}

/// A thread in the right panel. Make it with `cx.new` and [`ThreadPanel::new`].
pub struct ThreadPanel {
    session: Entity<Session>,
    feed: Feed<PanelModel>,
    views: ThreadViews,
    /// "Also send to #design": on or off, and its Tab stop.
    also: bool,
    also_focus: FocusHandle,
    /// Follow thread's Tab stop.
    follow: FocusHandle,
    close: FocusHandle,
}

impl EventEmitter<PanelEvent> for ThreadPanel {}

fn feed(panel: &mut ThreadPanel) -> &mut Feed<PanelModel> {
    &mut panel.feed
}

impl ThreadPanel {
    /// Thread `open`, opened in the engine beside the open channel (its replies load), with
    /// the replies and the composer `views` makes once it is open (the host's to make); Close
    /// thread takes focus through `close`. A forum post's comes with its title and replies as
    /// known when it opens (`post`), kept as the store moves them.
    pub fn new(
        session: Entity<Session>,
        open: ThreadRef,
        post: Option<PostHead>,
        close: FocusHandle,
        views: impl FnOnce(&mut Context<Self>) -> ThreadViews,
        cx: &mut Context<Self>,
    ) -> Self {
        session.update(cx, |s, cx| {
            s.handle(
                Intent::Conversation(ConversationIntent::OpenThread {
                    thread: open.thread,
                }),
                cx,
            );
        });
        let clock = Clock::current(cx);
        let args = PanelArgs {
            open,
            post,
            now: clock.minute(),
            calendar: clock.calendar().clone(),
        };
        let feed = Feed::new(&session, args, feed, cx);
        let views = views(cx);
        Self {
            session,
            feed,
            views,
            also: false,
            also_focus: cx.focus_handle().tab_stop(true),
            follow: cx.focus_handle().tab_stop(true),
            close,
        }
    }

    /// The thread it shows.
    #[must_use]
    pub fn thread(&self) -> ThreadRef {
        self.feed.model().open
    }

    /// The replies' view (tests).
    #[must_use]
    pub const fn replies(&self) -> &AnyView {
        &self.views.replies
    }

    /// The composer's view (tests).
    #[must_use]
    pub const fn composer(&self) -> &AnyView {
        &self.views.composer
    }

    /// A forum post's title and replies as the store has them now, kept as the last known
    /// (the store drops the post on another filter or sort).
    fn remember(&mut self, post: PostHead, cx: &mut Context<Self>) {
        let args = self.feed.memo().args();
        if args.post.as_ref() != Some(&post) {
            let args = PanelArgs {
                post: Some(post),
                ..args.clone()
            };
            self.feed.set_args(args, feed, cx);
        }
    }

    /// The panel closes or another thread takes its place: the composer's draft goes now.
    pub fn leave(&self, cx: &mut Context<Self>) {
        (self.views.leave)(cx);
    }

    /// Follows the thread, or stops (Follow thread pressed).
    pub fn set_following(&mut self, following: bool, cx: &mut Context<Self>) {
        let thread = self.thread().thread;
        self.session.update(cx, |s, cx| {
            s.handle(
                Intent::Conversation(ConversationIntent::SetThreadFollowing { thread, following }),
                cx,
            );
        });
    }

    /// Turns "Also send to" `on` or off (its checkbox does): the composer is told.
    pub fn set_also_send(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.also = on;
        (self.views.also_send)(on, window, cx);
        cx.notify();
    }
}

impl Render for ThreadPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PANEL_VIEW, cx);
        // A post's head moved in the store: kept as the last known, after this frame.
        if let Some(post) = self.feed.model().post.clone()
            && self.feed.memo().args().post.as_ref() != Some(&post)
        {
            cx.defer_in(window, move |panel, _, cx| panel.remember(post, cx));
        }
        let theme = std::sync::Arc::clone(cx.theme());
        let model = self.feed.model();
        let me = cx.weak_entity();
        // Shown once it is known whether you follow it (a forum post's thread too).
        let follow = model.following.map(|following| {
            let glyph = if following { Icon::Bell } else { Icon::BellOff };
            icon_button("thread-follow", glyph, words::FOLLOW)
                .toggle_state(following)
                .focusable(&self.follow)
                .on_click(cx.listener(move |panel, _: &ClickEvent, _, cx| {
                    panel.set_following(!following, cx);
                }))
        });
        let close = icon_button("thread-close", Icon::X, words::CLOSE)
            .shortcut(TOGGLE_RIGHT_PANEL)
            .focusable(&self.close)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.emit(PanelEvent::Close);
            }));
        div()
            .id("thread-panel")
            .size_full()
            .flex()
            .flex_col()
            .child(
                pane_header("thread-title", model.title.clone(), 2)
                    .kind(TitleKind::Pane)
                    .subtitle("thread-place", model.place_line.clone())
                    .children(follow)
                    .child(close),
            )
            // Thin, uncached: the replies' rows are the cached parts, so one reply's motion
            // redraws that row alone (docs/04 §7.3 "Row"; the right panel draws a thread thin).
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.views.replies.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .border_t(theme.line.divider)
                    .border_color(theme.colors.border_subtle)
                    .child(slot::composer(
                        (&self.views.composer, (self.views.composer_height)(cx)),
                        model.also_send.as_deref(),
                        self.also,
                        &self.also_focus,
                        move |on, window, cx| {
                            let _ = me.update(cx, |panel, cx| panel.set_also_send(on, window, cx));
                        },
                        window,
                        cx,
                    )),
            )
    }
}
