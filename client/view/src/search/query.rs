//! The search overlay's state (docs/04 §9.9 "Search overlay", catalog
//! 12.2): the field's words, the filters they hold, the search on its way
//! and the results so far. Plain Rust the overlay drives; it sends nothing
//! itself.
//!
//! - **Searches as you type** ([`Search::typed`], once the typing pauses:
//!   the host's debounce), one at a time and at most one each [`PACE`]: the
//!   next is asked for once the one on its way is answered, for the words
//!   as they are then. At Enter ([`Search::submit`]) and with a filter
//!   picked ([`Search::at_once`]) neither waits. Words that aren't a search
//!   yet (`from:`, half a date) ask nothing while typing; at Enter the
//!   contract's rule they break, the server's own, is said under the field
//!   and nothing goes.
//! - **Only the latest search's answer shows:** an answer to one another
//!   took the place of (or an older page) is dropped. What shows stays
//!   while the next is on its way.
//! - **Pages:** [`Search::more`] asks for the next page while the server
//!   has one ([`Search::has_more`]); its results are added after.
//! - **An empty field** shows no results: the recent searches instead.
//! - **Filters** are words in the field ([`filters`]), so a chip and the
//!   field never disagree.

use std::time::Duration;

use kizuna_client_core::backend::{
    ChannelId, MessageHit, MessageId, Moment, PersonId, SearchQuery,
};

use super::filters::{self, Filter};
use super::words;

/// The most results kept: past them, more words find better ones than more
/// pages do.
pub const RESULTS_MAX: usize = 200;

/// The least time between searches sent for the typing: the server takes one
/// a second from a connection (five at once), so slow typing never passes it,
/// and Enter, a filter and the next page have the rest.
pub const PACE: Duration = Duration::from_secs(1);

/// What the typing asks for now ([`Search::typed`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    /// This search.
    Ask(SearchQuery),
    /// Nothing yet: it is too soon after the last one; again after this long.
    Wait(Duration),
    /// Nothing: the words are asked for or answered, or aren't a search; or
    /// another search is on its way (again once it is answered).
    Nothing,
}

/// A result, as the overlay keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hit {
    pub message: MessageId,
    /// The channel it is in (a thread message's parent channel).
    pub channel: ChannelId,
    /// The thread it is in, if it is a thread's reply.
    pub thread: Option<ChannelId>,
    pub author: PersonId,
    pub at_ms: i64,
    /// About 200 characters around its first match, on one line.
    pub snippet: String,
    /// `[start, end)` in characters of `snippet`: the words that matched.
    pub highlights: Vec<(u32, u32)>,
}

impl Hit {
    /// The server's result as kept here.
    #[must_use]
    pub fn of(hit: &MessageHit) -> Self {
        let m = &hit.message;
        Self {
            message: m.id,
            channel: hit.channel,
            thread: (m.channel_id != hit.channel).then_some(m.channel_id),
            author: m.author_id,
            at_ms: m.created_at_ms,
            snippet: hit.snippet.clone(),
            highlights: hit.highlights.clone(),
        }
    }
}

/// The search overlay's state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Search {
    /// The field's words, as typed.
    text: String,
    /// The search (or page) on its way.
    asked: Option<SearchQuery>,
    /// The words the results answer (trimmed).
    searched: Option<String>,
    hits: Vec<Hit>,
    /// The server's next page (`None`: no more).
    next: Option<String>,
    /// Why the last search failed, or the rule its words broke.
    problem: Option<String>,
    /// The words of the search that failed last, while the field says them:
    /// typing doesn't ask for them again by itself.
    failed: Option<String>,
    /// When the last search went.
    went: Option<Moment>,
}

impl Search {
    /// The field's words.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The field now says `text`; true if that changed it. A rule shown for
    /// the old words goes; an empty field lets go of the results, and of the
    /// search on its way.
    pub fn set_text(&mut self, text: &str) -> bool {
        if self.text == text {
            return false;
        }
        text.clone_into(&mut self.text);
        self.problem = None;
        self.failed = None;
        if self.is_empty() {
            self.asked = None;
            self.searched = None;
            self.hits.clear();
            self.next = None;
        }
        true
    }

    /// The field says nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The typing paused, or the search on its way was answered, at `now`:
    /// what to ask for the field's words.
    pub fn typed(&mut self, now: Moment) -> Typed {
        if self.asked.is_some() || !self.wanted() {
            return Typed::Nothing;
        }
        let since = self.went.map(|went| now - went);
        if let Some(rest) = since.and_then(|since| PACE.checked_sub(since))
            && !rest.is_zero()
        {
            return Typed::Wait(rest);
        }
        self.submit().map_or(Typed::Nothing, Typed::Ask)
    }

    /// The field was written by a filter or a recent search: the search to
    /// send now, whatever is on its way (it takes its place).
    pub fn at_once(&mut self) -> Option<SearchQuery> {
        if self.is_asked() || !self.wanted() {
            return None;
        }
        self.submit().ok()
    }

    /// The field's words are a search not answered yet (nothing is said of
    /// words that aren't one: the person is still typing; Enter says it).
    fn wanted(&self) -> bool {
        let failed = self.failed.as_deref() == Some(self.text.trim());
        !self.is_empty()
            && !failed
            && !self.is_answered()
            && !filters::unfinished(&self.text)
            && self.query().check().is_ok()
    }

    /// A search (or a page) went to the server at `now`.
    pub const fn went(&mut self, now: Moment) {
        self.went = Some(now);
    }

    /// The search for the field's words, its first page.
    fn query(&self) -> SearchQuery {
        SearchQuery {
            query: self.text.trim().to_owned(),
            ..SearchQuery::default()
        }
    }

    /// The search for the field's words is on its way.
    #[must_use]
    pub fn is_asked(&self) -> bool {
        self.asked
            .as_ref()
            .is_some_and(|q| q.query == self.text.trim())
    }

    /// The results answer the field's words as they are.
    #[must_use]
    pub fn is_answered(&self) -> bool {
        self.asked.is_none() && self.searched() == Some(self.text.trim())
    }

    /// Enter: the search to send for the field's words, or the rule they
    /// break (said under the field; nothing goes).
    ///
    /// # Errors
    /// The contract's words for the rule broken.
    pub fn submit(&mut self) -> Result<SearchQuery, String> {
        let query = self.query();
        if let Err(rule) = query.check() {
            self.problem = Some(rule.to_owned());
            self.asked = None;
            return Err(rule.to_owned());
        }
        self.problem = None;
        self.failed = None;
        self.asked = Some(query.clone());
        Ok(query)
    }

    /// The next page's search, while there is one ([`Search::has_more`]) and
    /// nothing is on its way.
    pub fn more(&mut self) -> Option<SearchQuery> {
        if self.asked.is_some() || !self.has_more() {
            return None;
        }
        let cursor = self.next.clone()?;
        let query = SearchQuery {
            query: self.searched.clone()?,
            cursor,
            ..SearchQuery::default()
        };
        self.asked = Some(query.clone());
        Some(query)
    }

    /// The server answered `asked` with `hits` and the next page's cursor;
    /// true if shown (it is the latest search's).
    pub fn answered(
        &mut self,
        asked: &SearchQuery,
        hits: &[MessageHit],
        next: Option<String>,
    ) -> bool {
        if self.asked.as_ref() != Some(asked) {
            return false;
        }
        self.asked = None;
        if asked.cursor.is_empty() {
            self.hits.clear();
        }
        let room = RESULTS_MAX.saturating_sub(self.hits.len());
        self.hits.extend(hits.iter().take(room).map(Hit::of));
        self.searched = Some(asked.query.clone());
        self.next = next;
        self.problem = None;
        true
    }

    /// The search `asked` failed with `why` (the server's words: the index
    /// is down, a rule); true if shown.
    pub fn failed(&mut self, asked: &SearchQuery, why: &str) -> bool {
        if self.asked.as_ref() != Some(asked) {
            return false;
        }
        self.asked = None;
        self.problem = Some(why.to_owned());
        self.failed = Some(asked.query.clone());
        true
    }

    /// A search (or a page) is on its way.
    #[must_use]
    pub const fn waiting(&self) -> bool {
        self.asked.is_some()
    }

    /// The server has another page of results, and there is room for it.
    #[must_use]
    pub const fn has_more(&self) -> bool {
        self.next.is_some() && self.hits.len() < RESULTS_MAX
    }

    /// Under the results once as many as are kept show, and the server has
    /// more: how to find the rest.
    #[must_use]
    pub fn limit_line(&self) -> Option<&'static str> {
        (self.next.is_some() && !self.has_more()).then_some(words::RESULTS_LIMIT)
    }

    /// The results so far, best first.
    #[must_use]
    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    /// What was searched, if anything has been.
    #[must_use]
    pub fn searched(&self) -> Option<&str> {
        self.searched.as_deref()
    }

    /// Why the last search failed, or the rule the words broke.
    #[must_use]
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The line where the results go when the search found nothing: "No
    /// results for …", or, with filters alone, that nothing matches them.
    #[must_use]
    pub fn empty_line(&self) -> Option<String> {
        if !self.hits.is_empty() || self.problem.is_some() || self.asked.is_some() {
            return None;
        }
        self.searched.as_ref().map(|searched| {
            if filters::only_filters(searched) {
                words::NONE_MATCH_FILTERS.to_owned()
            } else {
                words::no_results(searched)
            }
        })
    }

    /// How many results there are, and in how many channels: over them, and
    /// said politely as they come ("20 results in 3 channels so far").
    #[must_use]
    pub fn count_line(&self) -> Option<String> {
        let mut channels: Vec<ChannelId> = self.hits.iter().map(|h| h.channel).collect();
        channels.sort_unstable();
        channels.dedup();
        (!self.hits.is_empty())
            .then(|| words::results(self.hits.len(), channels.len(), self.next.is_some()))
    }

    /// Whether `filter` is on in the field.
    #[must_use]
    pub fn is_on(&self, filter: Filter) -> bool {
        filters::is_on(&self.text, filter)
    }
}
