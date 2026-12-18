//! The search overlay's body (docs/04 §9.9 "Search overlay", catalog 12.2): the field, the
//! filter chips, the results and More results. The state is the view model's [`Search`]; the
//! rows are [`SearchModel`]'s; this view types, searches and draws.
//!
//! **Keys.** Focus starts in the field. Enter searches what it says; once results show for
//! it, ↑ ↓ move the keyboard's place among them (the list box's current option) and Enter
//! opens the one there, as a click on any does ([`SearchViewEvent::Open`]). Esc clears the
//! field, a second Esc closes the overlay. Each chip is a Tab stop.
//!
//! **Waiting.** A search on its way longer than `delay-pending` sways the field's icon and
//! says "Searching…" politely; it stops when the answer comes, which says how many results
//! came, or that none did.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window,
    div,
};
use kizuna_client_core::backend::SearchQuery;
use kizuna_client_view::search::{Filter, Search, SearchArgs, SearchModel, words};
use kizuna_session::{
    CommandId, Feed, Intent, MessagingIntent, MessagingReply, Outcome, Reply, Session,
    SessionEvent, rendered,
};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::chip::filter_chip;
use kizuna_ui_kit::form::{FieldLayout, FormField, TextField};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::status::inline_empty;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};

use crate::clock::Clock;
use crate::names::SEARCH_VIEW;
use crate::result_rows;

/// What the overlay asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchViewEvent {
    /// Open this result: its message, in context (the overlay closes).
    Open(kizuna_client_view::search::Jump),
}

/// A filter's glyph (§9.9).
const fn glyph(filter: Filter) -> Icon {
    match filter {
        Filter::From => Icon::User,
        Filter::In => Icon::Hash,
        Filter::HasFile => Icon::Paperclip,
        Filter::Date => Icon::Calendar,
        Filter::MentionsMe => Icon::At,
    }
}

/// The search overlay's body. Make it with `cx.new` and [`SearchView::new`].
pub struct SearchView {
    session: Entity<Session>,
    field: Entity<TextField>,
    search: Search,
    /// The search (or page) on its way.
    asked: Option<(CommandId, SearchQuery)>,
    feed: Feed<SearchModel>,
    /// The keyboard's place among the results.
    current: usize,
    /// The chips' Tab stops, and the filter menu's.
    chips: Vec<FocusHandle>,
    more: FocusHandle,
    /// Sways the field once the search waited `delay-pending`.
    pending: Option<Task<()>>,
    /// What the live region says now.
    said: SharedString,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<SearchViewEvent> for SearchView {}

impl SearchView {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
        let chips = Filter::ALL
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        Self {
            session,
            field,
            search: Search::default(),
            asked: None,
            feed,
            current: 0,
            chips,
            more: cx.focus_handle().tab_stop(true),
            pending: None,
            said: SharedString::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Where focus starts: the field.
    #[must_use]
    pub fn field_focus(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).editor().read(cx).focus_handle().clone()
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

    /// The field changed: a rule shown for the old words goes.
    fn typed(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        if self.search.set_text(&text) {
            self.show_problem(cx);
            cx.notify();
        }
    }

    /// Enter: opens the keyboard's result when the results answer the field as it is; else
    /// searches it.
    fn entered(&mut self, cx: &mut Context<Self>) {
        let answers = self.search.searched() == Some(self.search.text().trim());
        if answers && !self.search.hits().is_empty() && !self.search.waiting() {
            self.open(self.current, cx);
            return;
        }
        match self.search.submit() {
            Ok(query) => self.send(query, cx),
            Err(_) => self.show_problem(cx),
        }
        cx.notify();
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
        self.pending = None;
        self.field.update(cx, |f, cx| f.set_searching(false, cx));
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
        let mut args = self.feed.memo().args().clone();
        args.hits = self.search.hits().to_vec();
        args.now = Clock::current(cx).minute();
        self.feed.set_args(args, |v: &mut Self| &mut v.feed, cx);
        self.current = kept
            .and_then(|m| {
                self.feed
                    .model()
                    .results()
                    .position(|r| r.open.message == m)
            })
            .unwrap_or(if first { 0 } else { self.current });
        self.show_problem(cx);
        let said = self
            .search
            .count_line()
            .or_else(|| self.search.empty_line())
            .unwrap_or_default();
        self.say(said.into(), cx);
    }

    /// The next page.
    fn more_results(&mut self, cx: &mut Context<Self>) {
        if let Some(query) = self.search.more() {
            self.send(query, cx);
            cx.notify();
        }
    }

    /// A chip pressed: its word added to the field, or taken away.
    fn toggle(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.search.toggle(filter);
        let editor = self.field.read(cx).editor().clone();
        editor.update(cx, |e, cx| {
            e.clear(window, cx);
            e.type_text(&text, window, cx);
        });
        window.focus(&self.field_focus(cx), cx);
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
            cx.notify();
        }
    }

    /// Opens result `index`.
    fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(r) = self.feed.model().result(index) {
            cx.emit(SearchViewEvent::Open(r.open));
        }
    }

    /// The chips: From, In, Has a file, Date (their words), Mentions me (coming soon), and the
    /// filter menu (coming soon).
    fn filters(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut chips: Vec<AnyElement> = Filter::ALL
            .iter()
            .zip(&self.chips)
            .enumerate()
            .map(|(i, (filter, focus))| {
                let filter = *filter;
                let soon = filter.coming_soon();
                let mut chip = filter_chip(("search-filter", i), filter.label())
                    .icon(glyph(filter))
                    .toggle_state(self.search.is_on(filter))
                    .focusable(focus)
                    .disabled(soon.is_some())
                    .on_toggle({
                        let this = cx.weak_entity();
                        move |_, window, cx| {
                            let _ = this.update(cx, |v, cx| v.toggle(filter, window, cx));
                        }
                    });
                if let Some(soon) = soon {
                    chip = chip.reason(soon);
                }
                chip.into_any_element()
            })
            .collect();
        chips.push(
            icon_button("search-more-filters", Icon::Filter, words::MORE_FILTERS)
                .focusable(&self.more)
                .disabled(true)
                .reason(words::MORE_FILTERS_SOON)
                .into_any_element(),
        );
        chips
    }
}

impl Render for SearchView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SEARCH_VIEW, cx);
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let chips = self.filters(cx);
        let model = self.feed.model().clone();
        let this = cx.weak_entity();
        let results = (!model.rows.is_empty()).then(|| {
            result_rows::results(&model, self.current, move |index, cx| {
                let _ = this.update(cx, |v, cx| v.open(index, cx));
            })
        });
        let empty = self
            .search
            .empty_line()
            .filter(|_| model.rows.is_empty())
            .map(|line| inline_empty("search-empty", line, &theme));
        let more = (self.search.has_more() && !model.rows.is_empty()).then(|| {
            button("search-more", words::MORE_RESULTS)
                .variant(ButtonStyle::Secondary)
                .loading(self.search.waiting())
                .on_click(cx.listener(|v: &mut Self, _, _, cx| v.more_results(cx)))
        });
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
            .gap(s.s4)
            .on_action(cx.listener(|v: &mut Self, _: &MoveDown, _, cx| v.move_by(1, cx)))
            .on_action(cx.listener(|v: &mut Self, _: &MoveUp, _, cx| v.move_by(-1, cx)))
            .child(FormField::text("search-field", &self.field).layout(FieldLayout::Hidden))
            .child(
                div()
                    .id("search-filters")
                    .role(Role::Group)
                    .aria_label(SharedString::new_static(words::FILTERS))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(s.s2)
                    .children(chips),
            )
            .children(results)
            .children(empty)
            .children(more)
            .children(said)
    }
}
