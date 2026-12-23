//! The search overlay (docs/04 §9.9 "Search overlay", catalog 12.2): the field and the filter
//! chips ([`SearchView::head`], over the dialog's scrolling body), then the results and More
//! results, or, with nothing typed, the recent searches. The state is the view model's
//! [`Search`]; the rows are [`SearchModel`]'s; this view types, searches and draws. The chips
//! and what they open: `filters_row`.
//!
//! **Searching.** Once the typing pauses the field's words are searched, if they are a search
//! (`from:` alone isn't yet: nothing is said until Enter); Enter searches at once. Only the
//! latest search's answer shows, and what shows stays until it comes.
//!
//! **Keys.** Focus starts in the field. Once results show for what it says, ↑ ↓ move the
//! keyboard's place among them, kept in view, and Enter opens the one there, as a click on any
//! does ([`SearchViewEvent::Open`]). Esc clears the field, a second Esc closes the overlay.
//! Each chip is a Tab stop, and so is each recent search.
//!
//! **Waiting.** A search on its way longer than `delay-pending` sways the field's icon and
//! says "Searching…" politely; it stops when the answer comes, which says how many results
//! came, or that none did.
//!
//! **Recent searches** ([`Intent::RememberSearch`]): what was searched with Enter, or led to a
//! result opened; this device's, the person's own, gone when they sign out.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, SharedString, Styled as _, Subscription,
    Task, Window, div,
};
use kizuna_client_core::backend::SearchQuery;
use kizuna_client_view::search::{Search, SearchArgs, SearchModel, words};
use kizuna_session::{
    CommandId, Feed, Intent, MessagingIntent, MessagingReply, Observed, Outcome, Reply, Session,
    SessionEvent, Topic, WorkspaceId, observe_topic, rendered,
};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::form::{Debounce, FieldLayout, FormField, TextField};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::scroll::IntoView;
use kizuna_ui_kit::status::inline_empty;
use kizuna_ui_kit::text::muted;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};

use crate::clock::Clock;
use crate::ends::Ends;
use crate::filters_row::FiltersRow;
use crate::names::SEARCH_VIEW;
use crate::result_rows;

/// What the overlay asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchViewEvent {
    /// Open this result: its message, in context (the overlay closes).
    Open(kizuna_client_view::search::Jump),
}

/// The search overlay's view: its body, and its head ([`SearchView::head`]). Make it with
/// `cx.new` and [`SearchView::new`].
pub struct SearchView {
    pub(crate) session: Entity<Session>,
    /// The open workspace: its channels come first in the In picker.
    pub(crate) workspace: Option<WorkspaceId>,
    field: Entity<TextField>,
    pub(crate) search: Search,
    typing: Debounce,
    /// The search (or page) on its way.
    asked: Option<(CommandId, SearchQuery)>,
    feed: Feed<SearchModel>,
    /// The keyboard's place among the results.
    current: usize,
    /// Keeps it in sight in the dialog's body.
    into_view: IntoView,
    /// The chips, and what they open.
    pub(crate) filters: FiltersRow,
    /// The Tab stops under the results.
    pub(crate) ends: Ends,
    /// The recent searches' Tab stops.
    pub(crate) recent: Vec<FocusHandle>,
    /// Sways the field once the search waited `delay-pending`.
    pending: Option<Task<()>>,
    /// What the live region says now.
    said: SharedString,
    _recent: Observed,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<SearchViewEvent> for SearchView {}

impl SearchView {
    /// The overlay on `session`, `workspace` open.
    pub fn new(
        session: Entity<Session>,
        workspace: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| TextField::filter(words::SEARCH_FIELD, cx));
        let editor = field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_placeholder(words::SEARCH_PLACEHOLDER, cx));
        let subscriptions = [
            cx.subscribe_in(
                &editor,
                window,
                |view: &mut Self, _, event: &TextEditorEvent, _, cx| match event {
                    TextEditorEvent::Changed => view.typed(cx),
                    TextEditorEvent::Submit => view.entered(cx),
                },
            ),
            cx.subscribe(&session, |view: &mut Self, _, event: &SessionEvent, cx| {
                view.replied(event, cx);
            }),
        ];
        let clock = Clock::current(cx);
        let args = SearchArgs {
            hits: Vec::new(),
            now: clock.minute(),
            calendar: Arc::clone(clock.calendar()),
        };
        let feed = Feed::new(&session, args, |v: &mut Self| &mut v.feed, cx);
        let recent = observe_topic(
            &session,
            Topic::RecentSearches,
            cx,
            |_: &mut Self, _, cx| {
                cx.notify();
            },
        );
        let focus = field.read(cx).editor().read(cx).focus_handle().clone();
        let filters = FiltersRow::new(&session, &clock, &focus, cx);
        Self {
            session,
            workspace,
            field,
            search: Search::default(),
            typing: Debounce::default(),
            asked: None,
            feed,
            current: 0,
            into_view: IntoView::default(),
            filters,
            ends: Ends::new(cx),
            recent: Vec::new(),
            pending: None,
            said: SharedString::default(),
            _recent: recent,
            _subscriptions: subscriptions,
        }
    }

    /// Where focus starts: the field.
    #[must_use]
    pub fn field_focus(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).editor().read(cx).focus_handle().clone()
    }

    /// The results scroll through `scroll` (the dialog's body): the keyboard's place is kept in
    /// sight in it.
    pub fn scrolls_in(&mut self, scroll: &ScrollHandle) {
        self.into_view = IntoView::of(scroll);
    }

    /// The search's state (tests).
    #[must_use]
    pub const fn search(&self) -> &Search {
        &self.search
    }

    /// The rows as last built (tests).
    #[must_use]
    pub fn model(&self) -> &SearchModel {
        self.feed.model()
    }

    /// What the live region last said (tests).
    #[must_use]
    pub fn said(&self) -> &SharedString {
        &self.said
    }

    fn text(&self, cx: &App) -> String {
        self.field.read(cx).editor().read(cx).editor().plain_text()
    }

    /// The field changed: a rule shown for the old words goes, and once the typing pauses they
    /// are searched.
    fn typed(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        if !self.search.set_text(&text) {
            return;
        }
        self.words_changed(cx);
        self.typing.restart(cx, Self::search_typed);
    }

    /// The field's words are other than they were: the chips follow them, and an emptied field
    /// has no results.
    fn words_changed(&mut self, cx: &mut Context<Self>) {
        self.show_chips(cx);
        self.show_problem(cx);
        if self.search.is_empty() {
            self.said = SharedString::default();
            self.answered(cx);
            self.show_hits(cx);
            self.current = 0;
        }
        cx.notify();
    }

    /// Searches the field's words, if they are a search not made yet.
    fn search_typed(&mut self, cx: &mut Context<Self>) {
        self.typing.cancel();
        if let Some(query) = self.search.typed() {
            self.send(query, cx);
        }
        cx.notify();
    }

    /// Enter: opens the keyboard's result when the results answer the field as it is; else
    /// searches it now.
    fn entered(&mut self, cx: &mut Context<Self>) {
        self.typing.cancel();
        if self.search.is_answered() && !self.search.hits().is_empty() {
            self.open(self.current, cx);
            return;
        }
        if self.search.is_asked() {
            self.remember(cx);
            return;
        }
        match self.search.submit() {
            Ok(query) => {
                self.remember(cx);
                self.send(query, cx);
            }
            Err(_) => self.show_problem(cx),
        }
        cx.notify();
    }

    /// The field's words join the recent searches.
    pub(crate) fn remember(&self, cx: &mut Context<Self>) {
        let words = self.search.text().to_owned();
        self.session
            .update(cx, |s, cx| s.handle(Intent::RememberSearch { words }, cx));
    }

    /// Writes `text` in the field and searches it at once (a filter picked, a recent search);
    /// focus stays or goes to the field.
    pub(crate) fn say_and_search(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self.field.read(cx).editor().clone();
        editor.update(cx, |e, cx| {
            e.clear(window, cx);
            e.type_text(text, window, cx);
        });
        window.focus(&self.field_focus(cx), cx);
        if self.search.set_text(text) {
            self.words_changed(cx);
        }
        self.search_typed(cx);
    }

    /// Asks the server for `query` (a search, or its next page).
    fn send(&mut self, query: SearchQuery, cx: &mut Context<Self>) {
        let intent = Intent::Messaging(MessagingIntent::Search {
            query: query.clone(),
        });
        let answer = self.session.update(cx, |s, cx| s.handle(intent, cx));
        match answer {
            Outcome::Sent(id) => {
                self.asked = Some((id, query));
                self.wait(cx);
            }
            Outcome::Refused(refusal) => {
                self.search.failed(&query, refusal.message());
                self.show_problem(cx);
            }
            _ => {}
        }
    }

    /// Once the search waited `delay-pending`: the icon sways and "Searching…" is said.
    fn wait(&mut self, cx: &mut Context<Self>) {
        let delay: Duration = cx.theme().motion.delay.pending;
        self.pending = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(delay).await;
            let _ = view.update(cx, |view, cx| {
                if view.search.waiting() {
                    view.field.update(cx, |f, cx| f.set_searching(true, cx));
                    view.say(SharedString::new_static(words::SEARCHING), cx);
                }
            });
        }));
    }

    fn say(&mut self, words: SharedString, cx: &mut Context<Self>) {
        self.said = words;
        cx.notify();
    }

    /// The rule the words broke, or why the search failed, under the field (or nothing).
    fn show_problem(&self, cx: &mut Context<Self>) {
        let problem = self
            .search
            .problem()
            .map(|p| SharedString::from(p.to_owned()));
        let editor = self.field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_error(problem, cx));
    }

    /// The server answered the search on its way.
    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        let Some((_, asked)) = self.asked.take_if(|(asked, _)| *asked == *id) else {
            return;
        };
        let first = asked.cursor.is_empty();
        let shown = match result {
            Ok(Reply::Messaging(MessagingReply::Matches(found))) => {
                self.search
                    .answered(&asked, &found.hits, found.next_cursor.clone())
            }
            Ok(_) => false,
            Err(error) => self.search.failed(&asked, error.message()),
        };
        self.answered(cx);
        if !shown {
            return;
        }
        // A next page can join groups above the keyboard's place: it stays on its result.
        let kept = (!first)
            .then(|| {
                self.feed
                    .model()
                    .result(self.current)
                    .map(|r| r.open.message)
            })
            .flatten();
        self.show_hits(cx);
        self.current = kept
            .and_then(|m| {
                self.feed
                    .model()
                    .results()
                    .position(|r| r.open.message == m)
            })
            .unwrap_or(if first { 0 } else { self.current });
        if first {
            // New results start at their top.
            self.into_view.moved_to(0);
        }
        self.show_problem(cx);
        let said = self
            .search
            .count_line()
            .or_else(|| self.search.empty_line())
            .unwrap_or_default();
        self.say(said.into(), cx);
    }

    /// Nothing is on its way any more: the field's icon stops.
    fn answered(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        self.field.update(cx, |f, cx| f.set_searching(false, cx));
    }

    /// The rows follow the results.
    fn show_hits(&mut self, cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        args.hits = self.search.hits().to_vec();
        args.now = Clock::current(cx).minute();
        self.feed.set_args(args, |v: &mut Self| &mut v.feed, cx);
    }

    /// The next page.
    pub(crate) fn more_results(&mut self, cx: &mut Context<Self>) {
        if let Some(query) = self.search.more() {
            self.send(query, cx);
            cx.notify();
        }
    }

    /// ↑ ↓ in the field.
    fn move_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.search.hits().len();
        if len == 0 {
            return;
        }
        let next = self.current.saturating_add_signed(delta).min(len - 1);
        if next != self.current {
            self.current = next;
            self.into_view.moved_to(next);
            cx.notify();
        }
    }

    /// Opens result `index`.
    fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = self.feed.model().result(index).map(|r| r.open) {
            self.remember(cx);
            cx.emit(SearchViewEvent::Open(open));
        }
    }

    /// The field over its filters: what stays put over the dialog's body. ↑ ↓ in the field move
    /// the keyboard's place among the results.
    pub fn head(view: &Entity<Self>, cx: &mut App) -> AnyElement {
        view.update(cx, |v, cx| {
            let filters = v.filters(cx);
            div()
                .id("search-head")
                .relative()
                .flex()
                .flex_col()
                .gap(cx.theme().space.s4)
                .child(
                    div()
                        .on_action(
                            cx.listener(|v: &mut Self, _: &MoveDown, _, cx| v.move_by(1, cx)),
                        )
                        .on_action(cx.listener(|v: &mut Self, _: &MoveUp, _, cx| v.move_by(-1, cx)))
                        .child(
                            FormField::text("search-field", &v.field).layout(FieldLayout::Hidden),
                        ),
                )
                .child(filters)
                .into_any_element()
        })
    }
}

impl Render for SearchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SEARCH_VIEW, cx);
        let theme = Arc::clone(cx.theme());
        let start = self.search.is_empty().then(|| self.start(cx));
        let model = self.feed.model().clone();
        let this = cx.weak_entity();
        let count = self.search.count_line().map(muted);
        let results = (!model.rows.is_empty()).then(|| {
            result_rows::results(&model, self.current, &self.into_view, move |index, cx| {
                let _ = this.update(cx, |v, cx| v.open(index, cx));
            })
        });
        let empty = self
            .search
            .empty_line()
            .filter(|_| model.rows.is_empty())
            .map(|line| inline_empty("search-empty", line, &theme));
        let (clear, more) = self.ends(empty.is_some(), window, cx);
        let limit = self
            .search
            .limit_line()
            .map(|line| muted(line).readable("search-limit"));
        let said = (!self.said.is_empty()).then(|| {
            live(
                div()
                    .id("search-said")
                    .role(Role::Status)
                    .aria_label(self.said.clone())
                    .absolute()
                    .size_0(),
                Politeness::Polite,
            )
        });
        div()
            .id("search")
            .relative()
            .flex()
            .flex_col()
            .gap(theme.space.s4)
            .children(start)
            .children(count)
            .children(results)
            .children(empty)
            .children(clear)
            .children(more)
            .children(limit)
            .children(said)
    }
}
