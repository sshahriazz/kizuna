//! A forum channel's grid (9.5; the sample's forum grid): its posts as cards under a bar with
//! the forum's tags as filter chips, the sort and New post.
//!
//! - It asks for its first page as it shows, unless it is in or on its way (a forum opened
//!   before keeps its sort and filter); the model says which state it is in (skeleton, screen
//!   error with Try again, an empty state, the cards).
//! - A tag chip filters to posts with any of the tags on; the sort picks the order (pinned
//!   posts first in each). Either starts over from the first page. While a filter hides every
//!   post, "No posts with these tags" offers Show every post.
//! - The cards are one roving list: Tab enters it once, the arrows, Home End and type-ahead
//!   move, the card with focus scrolls into view; Enter, Space or a click opens its post
//!   ([`ForumEvent::Open`]: the host shows its thread in the right panel). Nearing the end
//!   loads the next page; while it comes the list's end says so, and if it failed it says that
//!   with Try again.
//! - New post asks the host to start one ([`ForumEvent::NewPost`]).
//! - The minute turns the cards' "3 h ago" each minute.

use std::time::Duration;

use gpui::{Context, Entity, EventEmitter, ScrollHandle, Task};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::forum::{
    ChannelId, ForumArgs, ForumModel, ForumQuery, ForumSort, ForumState, ForumTagId, WorkspaceId,
    words,
};
use kizuna_client_view::threads::ThreadRef;
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, screen_error, skeleton};

use crate::clock::Clock;
use crate::names::FORUM_VIEW;

/// How many cards the skeleton stands for.
const SKELETON_CARDS: usize = 4;

/// What the grid asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForumEvent {
    /// Open this post's thread in the right panel.
    Open(ThreadRef),
    /// Start a post in this forum.
    NewPost,
}

/// A forum's grid. Make it with `cx.new` and [`ForumScreen::new`] as the forum shows.
pub struct ForumScreen {
    pub(crate) session: Entity<Session>,
    pub(crate) feed: Feed<ForumModel>,
    pub(crate) cards: RovingList,
    /// The model build the roving list was labelled from.
    labelled: Option<u64>,
    /// The tag chips' Tab stops, one per tag shown so far.
    pub(crate) tag_stops: Vec<FocusHandle>,
    pub(crate) sort: FocusHandle,
    pub(crate) new_post: FocusHandle,
    pub(crate) show_all: FocusHandle,
    pub(crate) scroll: ScrollHandle,
    root: FocusHandle,
    _minutes: Task<()>,
}

impl EventEmitter<ForumEvent> for ForumScreen {}

pub(crate) fn feed(screen: &mut ForumScreen) -> &mut Feed<ForumModel> {
    &mut screen.feed
}

impl ForumScreen {
    /// The grid of `forum` (of `workspace`).
    pub fn new(
        session: Entity<Session>,
        forum: ChannelId,
        workspace: Option<WorkspaceId>,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = Clock::current(cx);
        let args = ForumArgs {
            forum,
            workspace,
            window: ListWindow::new(0, ListWindow::MAX_ROWS),
            now: clock.minute(),
            calendar: clock.calendar().clone(),
        };
        let feed = Feed::new(&session, args, feed, cx);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let new_post = stop(cx);
        focus::name_with(&new_post, || format!("button:{}", words::NEW_POST), cx);
        let screen = Self {
            session,
            feed,
            cards: RovingList::new(Vec::new(), false, cx),
            labelled: None,
            tag_stops: Vec::new(),
            sort: stop(cx),
            new_post,
            show_all: stop(cx),
            scroll: ScrollHandle::new(),
            root: cx.focus_handle(),
            _minutes: Self::minutes(cx),
        };
        screen.ask_first(cx);
        screen
    }

    /// The forum it shows.
    #[must_use]
    pub fn forum(&self) -> ChannelId {
        self.feed.memo().args().forum
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &ForumModel {
        self.feed.model()
    }

    pub(crate) fn intent(&self, intent: ConversationIntent, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(Intent::Conversation(intent), cx);
        });
    }

    /// The first page in `query`'s sort and filter.
    pub(crate) fn ask(&self, query: ForumQuery, cx: &mut Context<Self>) {
        self.intent(ConversationIntent::FetchForumPosts { query }, cx);
    }

    /// The first page, unless it is in or on its way (in the sort and filter shown before).
    fn ask_first(&self, cx: &mut Context<Self>) {
        let forum = self.forum();
        let asked = {
            let forums = self.session.read(cx).engine().forums();
            forums.loaded(forum) || forums.fetching(forum)
        };
        if !asked {
            let query = self.feed.model().query.clone();
            self.ask(query, cx);
        }
    }

    /// The first page again (the screen error's Try again).
    pub(crate) fn retry_first(&self, cx: &mut Context<Self>) {
        let query = self.feed.model().query.clone();
        self.ask(query, cx);
    }

    /// The next page, if there is one (and room for it), none is on its way and the last
    /// didn't fail (that one waits for its Try again).
    pub(crate) fn more(&self, cx: &mut Context<Self>) {
        let model = self.feed.model();
        if model.more && !model.loading_more && model.error.is_none() {
            let forum = self.forum();
            self.intent(ConversationIntent::FetchMoreForumPosts { forum }, cx);
        }
    }

    /// Filters by `tag` too, or not any more.
    pub fn toggle_tag(&mut self, tag: ForumTagId, cx: &mut Context<Self>) {
        let query = self.feed.model().toggled(tag);
        self.ask(query, cx);
    }

    /// Orders the posts by `sort`.
    pub fn set_sort(&mut self, sort: ForumSort, cx: &mut Context<Self>) {
        if self.feed.model().query.sort != sort {
            let query = self.feed.model().sorted(sort);
            self.ask(query, cx);
        }
    }

    /// Every post again (Show every post).
    pub fn clear_tags(&mut self, cx: &mut Context<Self>) {
        let query = self.feed.model().unfiltered();
        self.ask(query, cx);
    }

    /// Turns the cards' minute as each minute starts.
    fn minutes(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |screen, cx| {
            loop {
                let wait = cx.update(|cx| Clock::current(cx).until_next_minute());
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                let turned = screen.update(cx, |screen, cx| {
                    let args = ForumArgs {
                        now: Clock::current(cx).minute(),
                        ..screen.feed.memo().args().clone()
                    };
                    screen.feed.set_args(args, feed, cx);
                });
                if turned.is_err() {
                    return;
                }
            }
        })
    }

    /// The cards' keys for the roving list, when the model was rebuilt; a Tab stop for each
    /// tag.
    fn relabel(&mut self, cx: &mut Context<Self>) {
        let builds = self.feed.memo().builds();
        if self.labelled == Some(builds) {
            return;
        }
        self.labelled = Some(builds);
        let model = self.feed.model();
        // Kept by post (titles may repeat); type-ahead matches the titles.
        let keys = model
            .cards
            .rows
            .iter()
            .map(|c| SharedString::from(c.key.clone()))
            .collect();
        let labels = model
            .cards
            .rows
            .iter()
            .map(|c| SharedString::from(c.title.clone()))
            .collect();
        let tags = model.tags.len();
        self.cards.set_keyed(keys, labels, cx);
        while self.tag_stops.len() < tags {
            let stop = cx.focus_handle().tab_stop(true);
            self.tag_stops.push(stop);
        }
    }

    /// The grid's body for its state: the skeleton, the screen error, an empty state, or the
    /// cards.
    fn body(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let model = self.feed.model();
        match model.state {
            ForumState::Loading => skeleton(
                "forum-loading",
                words::LOADING,
                SkeletonShape::Rows(SKELETON_CARDS),
            )
            .into_any_element(),
            ForumState::Failed => {
                let detail = model.error.clone().unwrap_or_default();
                screen_error("forum-failed", words::LOAD_FAILED, detail)
                    .on_retry(cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.retry_first(cx);
                    }))
                    .into_any_element()
            }
            ForumState::Ready if model.cards.total > 0 => self.list(window, cx),
            ForumState::Ready if model.filtered => {
                // New post is the grid's one primary.
                let show_all = button("forum-show-all", words::SHOW_ALL)
                    .variant(ButtonStyle::Secondary)
                    .focusable(&self.show_all)
                    .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.clear_tags(cx);
                    }));
                empty_state("forum-none-tagged", Icon::Tag, words::NONE_TAGGED)
                    .sentence(words::NONE_TAGGED_SENTENCE)
                    .level(2)
                    .action(show_all)
                    .into_any_element()
            }
            ForumState::Ready => empty_state("forum-empty", Icon::Forum, words::EMPTY)
                .sentence(words::EMPTY_SENTENCE)
                .level(2)
                .into_any_element(),
        }
    }
}

impl Render for ForumScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(FORUM_VIEW, cx);
        self.cards.sync(window);
        self.relabel(cx);
        let body = self.body(window, cx);
        let bar = self.bar(cx);
        div()
            .id("forum-screen")
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .child(bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(body),
            )
    }
}
