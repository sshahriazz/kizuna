//! A forum channel's grid (9.5; the sample's forum grid): its posts as cards under a bar with
//! the forum's tags as filter chips, the sort and New post.
//!
//! - It asks for its first page as it shows, unless it is in or on its way (a forum opened
//!   before keeps its sort and filter); the model says which state it is in (skeleton, screen
//!   error with Try again, an empty state, the cards).
//! - A tag chip filters to posts with any of the tags on; the sort picks the order (pinned
//!   posts first in each). Either starts over from the first page. While a filter hides every
//!   post, "No posts with these tags" offers Show every post.
//! - The cards ([`crate::grid`]): Enter, Space or a click opens a post ([`ForumEvent::Open`]:
//!   the host shows its thread in the right panel); its menu edits it or pins it. Nearing the
//!   end loads the next page; while it comes the list's end says so, and if it failed it says
//!   that with Try again.
//! - New post asks the host to start one ([`ForumEvent::NewPost`]); Manage tags, for who
//!   manages the forum, opens its dialog ([`ForumDialogs`], the host's).
//! - The minute turns the cards' "3 h ago" each minute.

use std::time::Duration;

use gpui::{Context, Entity, EventEmitter, Task};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::forum::{
    ChannelId, ForumArgs, ForumModel, ForumQuery, ForumSort, ForumState, ForumTagId, WorkspaceId,
    words,
};
use kizuna_client_view::threads::ThreadRef;
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::Menu;
use kizuna_ui_kit::overlay::Slot;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, screen_error, skeleton};

use crate::ForumDialogs;
use crate::clock::Clock;
use crate::grid::Grid;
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
    pub(crate) grid: Grid,
    /// A card's menu while open.
    pub(crate) menu: Slot<Menu>,
    /// Where a post is edited and pinned, and the tags are set (the host's).
    pub(crate) dialogs: Entity<ForumDialogs>,
    /// The tag chips' Tab stops, one per tag shown so far.
    pub(crate) tag_stops: Vec<FocusHandle>,
    pub(crate) manage_tags: FocusHandle,
    pub(crate) sort: FocusHandle,
    pub(crate) new_post: FocusHandle,
    pub(crate) show_all: FocusHandle,
    root: FocusHandle,
    _minutes: Task<()>,
}

impl EventEmitter<ForumEvent> for ForumScreen {}

pub(crate) fn feed(screen: &mut ForumScreen) -> &mut Feed<ForumModel> {
    &mut screen.feed
}

impl ForumScreen {
    /// The grid of `forum` (of `workspace`), its changes made in `dialogs`.
    pub fn new(
        session: Entity<Session>,
        dialogs: Entity<ForumDialogs>,
        forum: ChannelId,
        workspace: Option<WorkspaceId>,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = Clock::current(cx);
        let args = ForumArgs {
            forum,
            workspace,
            window: ListWindow::around(&(0..0), usize::MAX),
            now: clock.minute(),
            calendar: clock.calendar().clone(),
        };
        let feed = Feed::new(&session, args, feed, cx);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let new_post = stop(cx);
        focus::name_with(&new_post, || format!("button:{}", words::NEW_POST), cx);
        let root = cx.focus_handle();
        let screen = Self {
            session,
            feed,
            grid: Grid::new(cx),
            menu: Slot::new(&root),
            dialogs,
            tag_stops: Vec::new(),
            manage_tags: stop(cx),
            sort: stop(cx),
            new_post,
            show_all: stop(cx),
            root,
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

    /// The card with the keys, by its place (tests).
    #[must_use]
    pub fn card_at(&self) -> usize {
        self.grid.cards.active()
    }

    /// The first card on screen and where its row starts there (tests: what is on screen stays
    /// where it is).
    #[must_use]
    pub fn first_on_screen(&self) -> Option<(ChannelId, Pixels)> {
        self.grid.first_on_screen()
    }

    /// Whether card `index` is fully on screen (tests).
    #[must_use]
    pub fn card_shown(&self, index: usize) -> bool {
        self.grid.card_shown(index)
    }

    /// Manage tags: the forum's tags in their dialog.
    pub(crate) fn edit_tags(&self, window: &mut Window, cx: &mut Context<Self>) {
        let forum = self.forum();
        self.dialogs
            .update(cx, |d, cx| d.manage_tags(forum, window, cx));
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

    /// The grid's body for its state: the skeleton, the screen error, an empty state, or the
    /// cards.
    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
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
            ForumState::Ready if model.cards.total > 0 => self.cards(cx),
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
        self.place_cards(window, cx);
        let body = self.body(cx);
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
            .children(self.menu.render())
    }
}
