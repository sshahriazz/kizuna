//! What the search overlay asks the server, and when: at most one search on its way for the
//! typing and about one a second ([`Search::typed`]), so slow typing stays under the server's
//! limit; Enter, a filter and a recent search go at once, taking the place of the one on its way.
//! An answer shows if nothing took its search's place, even with the field further on; then the
//! field as it is is asked for.

use std::time::Duration;

use gpui::{Context, Window};
use kizuna_client_core::backend::SearchQuery;
use kizuna_client_view::search::{Typed, words};
use kizuna_session::{Intent, MessagingIntent, MessagingReply, Outcome, Reply, SessionEvent};
use kizuna_ui_kit::prelude::*;

use super::SearchView;
use crate::clock::Clock;

impl SearchView {
    /// The field changed: a rule shown for the old words goes, and once the typing pauses they
    /// are searched.
    pub(super) fn typed(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        if !self.search.set_text(&text) {
            return;
        }
        self.words_changed(cx);
        self.pace = None;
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

    /// The typing paused, or the search on its way was answered: searches the field's words now,
    /// or once the last search is long enough ago (typing meanwhile starts the pause over).
    fn search_typed(&mut self, cx: &mut Context<Self>) {
        self.typing.cancel();
        self.pace = None;
        let now = self.session.read(cx).now(cx);
        match self.search.typed(now) {
            Typed::Ask(query) => self.send(query, cx),
            Typed::Wait(rest) => {
                self.pace = Some(cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(rest).await;
                    let _ = view.update(cx, Self::search_typed);
                }));
            }
            Typed::Nothing => {}
        }
        cx.notify();
    }

    /// Enter: opens the keyboard's result when the results answer the field as it is; else
    /// searches it now.
    pub(super) fn entered(&mut self, cx: &mut Context<Self>) {
        self.typing.cancel();
        self.pace = None;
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
        self.typing.cancel();
        self.pace = None;
        if let Some(query) = self.search.at_once() {
            self.send(query, cx);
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
                self.search.went(self.session.read(cx).now(cx));
                self.asked = Some((id, query));
                // A failure said before is over.
                self.show_problem(cx);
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

    /// The server answered the search on its way: shown, then the field is searched if it went on
    /// meanwhile.
    pub(super) fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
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
        if shown {
            self.show_answer(first, cx);
        }
        if !self.typing.waiting() {
            self.search_typed(cx);
        }
    }

    /// The results are other than they were: the `first` page of a search, or a next one.
    fn show_answer(&mut self, first: bool, cx: &mut Context<Self>) {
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
        // With the field further on, its own answer is said, not each one on the way there.
        let said = Some(&self.search)
            .filter(|s| s.is_answered())
            .and_then(|s| s.count_line().or_else(|| s.empty_line()))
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
}
