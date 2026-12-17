//! The threads inbox (9.4; the sample's Threads screen): the threads you follow as cards, in
//! the reading width, under a bar with how many have new replies and Mark all read.
//!
//! - It asks for its first page as it shows, unless it is in or on its way; the model says
//!   which state it is in (skeleton, screen error with Try again, empty state, the cards).
//! - The cards are one roving list: Tab enters it once, ↑ ↓ Home End and type-ahead move,
//!   the card with focus scrolls into view; Enter, Space or a click opens its thread
//!   ([`ThreadsEvent::Open`]: the host shows it in the right panel).
//! - Nearing the end (by keyboard or the wheel) loads the next page, up to the list's window
//!   ([`ListWindow::MAX_ROWS`] cards); while it comes the list's end says so, and if it failed
//!   it says that with Try again. The first page asked again (a thread followed since) that
//!   fails says so there too, and its Try again asks for the first page.
//! - Mark all read reads the loaded cards; with none unread it is disabled.
//! - The minute turns the cards' "last 3 min ago" each minute.

use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, Entity, EventEmitter, ScrollEvent, ScrollHandle, Task};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::threads::{InboxArgs, InboxModel, InboxState, ThreadRef, words};
use kizuna_session::{Feed, Intent, Session, WorkspaceId, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scrollbar;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, inline_error, screen_error, skeleton};
use kizuna_ui_kit::text::{muted, secondary};

use crate::card;
use crate::clock::Clock;
use crate::names::INBOX_VIEW;

/// How many cards the skeleton stands for.
const SKELETON_CARDS: usize = 5;
/// The next page is asked for this many cards before the end.
const NEAR_END: usize = 3;

/// What the inbox asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadsEvent {
    /// Open this thread in the right panel.
    Open(ThreadRef),
}

/// The threads inbox. Make it with `cx.new` and [`ThreadsScreen::new`] as the Threads place
/// shows.
pub struct ThreadsScreen {
    session: Entity<Session>,
    feed: Feed<InboxModel>,
    cards: RovingList,
    /// The model build the roving list was labelled from.
    labelled: Option<u64>,
    mark_read: FocusHandle,
    scroll: ScrollHandle,
    root: FocusHandle,
    _minutes: Task<()>,
}

impl EventEmitter<ThreadsEvent> for ThreadsScreen {}

fn feed(screen: &mut ThreadsScreen) -> &mut Feed<InboxModel> {
    &mut screen.feed
}

fn cards(screen: &mut ThreadsScreen) -> &mut RovingList {
    &mut screen.cards
}

impl ThreadsScreen {
    /// The inbox of `workspace`'s threads (`None`: every workspace's, and DMs').
    pub fn new(
        session: Entity<Session>,
        workspace: Option<WorkspaceId>,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = Clock::current(cx);
        let args = InboxArgs {
            workspace,
            window: ListWindow::new(0, ListWindow::MAX_ROWS),
            now: clock.minute(),
            calendar: clock.calendar().clone(),
        };
        let feed = Feed::new(&session, args, feed, cx);
        let mark_read = cx.focus_handle().tab_stop(true);
        focus::name_with(
            &mark_read,
            || format!("button:{}", words::MARK_ALL_READ),
            cx,
        );
        let screen = Self {
            session,
            feed,
            cards: RovingList::new(Vec::new(), false, cx),
            labelled: None,
            mark_read,
            scroll: ScrollHandle::new(),
            root: cx.focus_handle(),
            _minutes: Self::minutes(cx),
        };
        screen.ask_first(cx);
        screen
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &InboxModel {
        self.feed.model()
    }

    fn intent(&self, intent: ConversationIntent, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(Intent::Conversation(intent), cx);
        });
    }

    /// The first page, unless it is in or on its way for this workspace.
    fn ask_first(&self, cx: &mut Context<Self>) {
        let workspace = self.feed.memo().args().workspace;
        let asked = {
            let threads = self.session.read(cx).engine().threads();
            threads.wanted()
                && threads.first_page().workspace == workspace
                && (threads.loaded() || threads.fetching())
        };
        if !asked {
            self.retry_first(cx);
        }
    }

    /// The first page again (the screen error's Try again).
    fn retry_first(&self, cx: &mut Context<Self>) {
        let workspace = self.feed.memo().args().workspace;
        self.intent(ConversationIntent::FetchFollowedThreads { workspace }, cx);
    }

    /// The next page, if there is one, none is on its way and the last didn't fail (that
    /// one waits for its Try again).
    fn more(&self, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let room = model.cards.total < ListWindow::MAX_ROWS;
        if room && model.more && !model.loading_more && model.error.is_none() {
            self.intent(ConversationIntent::FetchMoreFollowedThreads, cx);
        }
    }

    /// The wheel moved the list: near its end, the next page.
    fn scrolled(&mut self, cx: &mut Context<Self>) {
        let left = self.scroll.max_offset().y + self.scroll.offset().y;
        if left <= cx.theme().layout.panel {
            self.more(cx);
        }
    }

    /// The keyboard moved to card `index`: it scrolls into view; near the end, the next page.
    fn moved(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll.scroll_to_item(index);
        if index + NEAR_END >= self.cards.len() {
            self.more(cx);
        }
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
                    let args = InboxArgs {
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

    /// The cards' keys for the roving list, when the model was rebuilt.
    fn relabel(&mut self, cx: &mut Context<Self>) {
        let builds = self.feed.memo().builds();
        if self.labelled == Some(builds) {
            return;
        }
        self.labelled = Some(builds);
        let labels = self
            .feed
            .model()
            .cards
            .rows
            .iter()
            .map(|c| SharedString::from(c.key.clone()))
            .collect();
        self.cards.set_labels(labels, cx);
    }

    /// The bar over the cards: how many have new replies, and Mark all read.
    fn bar(&self, cx: &mut Context<Self>) -> Div {
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let model = self.feed.model();
        let mark = button("threads-mark-read", words::MARK_ALL_READ)
            .variant(ButtonStyle::Ghost)
            .icon(Icon::Check)
            .focusable(&self.mark_read)
            .disabled(!model.mark_all)
            .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
                screen.intent(ConversationIntent::MarkFollowedThreadsRead, cx);
            }));
        div()
            .flex_none()
            .w_full()
            .max_w(theme.layout.reading_max)
            .flex()
            .items_center()
            .justify_between()
            .gap(s.s2)
            .child(
                div()
                    .min_w_0()
                    .child(secondary(model.unread_label.clone()).readable("threads-summary")),
            )
            .child(mark)
    }

    /// The list's end: the next page coming, or a page failed with Try again (asking for that
    /// page: the next, or the first again).
    fn footer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = self.feed.model();
        if model.loading_more {
            return Some(
                div()
                    .child(muted(words::LOADING_MORE).readable("threads-loading-more"))
                    .into_any_element(),
            );
        }
        model.error.as_ref()?;
        let (more, said) = if model.more_failed {
            (true, words::MORE_FAILED)
        } else {
            (false, words::LOAD_FAILED)
        };
        let screen = cx.weak_entity();
        Some(
            inline_error("threads-more-failed", said)
                .on_retry(move |_, _, cx| {
                    let _ = screen.update(cx, |screen, cx| {
                        if more {
                            screen.intent(ConversationIntent::FetchMoreFollowedThreads, cx);
                        } else {
                            screen.retry_first(cx);
                        }
                    });
                })
                .into_any_element(),
        )
    }

    /// The cards, a list that scrolls with its bar over its right edge.
    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let (s, l) = (&theme.space, &theme.layout);
        let model = self.feed.model();
        let total = model.cards.total;
        let mut list = div()
            .id("threads-list")
            .role(Role::List)
            .aria_label(SharedString::new_static(words::LIST))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .items_center()
            .gap(s.s2)
            .px(s.s4)
            .pb(s.s4)
            .on_scroll(cx.listener(|screen, _: &ScrollEvent, _, cx| {
                screen.scrolled(cx);
            }));
        for (i, thread) in model.cards.rows.iter().enumerate() {
            let open = thread.open;
            let on_open = cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(ThreadsEvent::Open(open));
            });
            let at = model.cards.start + i;
            list = list.child(card::item(
                at,
                total,
                thread,
                &self.cards.handle(i),
                on_open,
                cx,
            ));
        }
        let list = focus::roving(list, Axis::Vertical, cards, Self::moved, cx);
        let footer = self.footer(cx);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(list)
                    .child(scrollbar("threads-bar", &self.scroll)),
            )
            .children(footer.map(|f| {
                div()
                    .flex_none()
                    .w_full()
                    .max_w(l.reading_max)
                    .mx_auto()
                    .px(s.s4)
                    .pb(s.s4)
                    .child(f)
            }))
            .into_any_element()
    }
}

impl Render for ThreadsScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(INBOX_VIEW, cx);
        self.cards.sync(window);
        self.relabel(cx);
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let model = self.feed.model();
        let (state, empty) = (model.state, model.cards.total == 0);
        let body = match state {
            InboxState::Loading => skeleton(
                "threads-loading",
                words::LOADING,
                SkeletonShape::Rows(SKELETON_CARDS),
            )
            .into_any_element(),
            InboxState::Failed => {
                let detail = model.error.clone().unwrap_or_default();
                screen_error("threads-failed", words::LOAD_FAILED, detail)
                    .on_retry(cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.retry_first(cx);
                    }))
                    .into_any_element()
            }
            InboxState::Ready if empty => empty_state("threads-empty", Icon::Threads, words::EMPTY)
                .sentence(words::EMPTY_SENTENCE)
                .level(2)
                .into_any_element(),
            InboxState::Ready => self.list(cx),
        };
        let bar = (state == InboxState::Ready).then(|| {
            div()
                .flex_none()
                .w_full()
                .flex()
                .justify_center()
                .px(s.s4)
                .py(s.s2)
                .child(self.bar(cx))
        });
        div()
            .id("threads-screen")
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .children(bar)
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
