//! The search overlay's state (docs/04 §9.9 "Search overlay", catalog
//! 12.2): the field's words, the filters they hold, the search on its way
//! and the results so far. Plain Rust the overlay drives; it sends nothing
//! itself.
//!
//! - **Enter searches** ([`Search::submit`]): `messaging.search_messages`
//!   takes a search a second (bursts of five), so typing alone asks
//!   nothing. The words are checked by the contract's syntax first, the
//!   server's own; a rule broken is said under the field and nothing goes.
//! - **Only the latest answer shows:** an answer to an older search (or an
//!   older page) is dropped.
//! - **Pages:** [`Search::more`] asks for the next page while the server
//!   has one ([`Search::has_more`]); its results are added after.
//! - **Filters** are words in the field (`from:`, `in:`, `has:file`,
//!   `after:`), so a chip and the field never disagree: a chip is on while
//!   the field has its word, and pressing it adds or takes the word away
//!   ([`Search::toggle`]). "Mentions me" has no server filter yet.

use kizuna_client_core::backend::{ChannelId, MessageHit, MessageId, PersonId, SearchQuery};

use super::words;

/// A filter chip (docs/04 §9.9: From, In, Has a file, Date, Mentions me).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Filter {
    From,
    In,
    HasFile,
    Date,
    MentionsMe,
}

impl Filter {
    pub const ALL: [Self; 5] = [
        Self::From,
        Self::In,
        Self::HasFile,
        Self::Date,
        Self::MentionsMe,
    ];

    /// Its label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::From => words::FROM,
            Self::In => words::IN,
            Self::HasFile => words::HAS_FILE,
            Self::Date => words::DATE,
            Self::MentionsMe => words::MENTIONS_ME,
        }
    }

    /// Why it can't be used yet (`None`: it can).
    #[must_use]
    pub const fn coming_soon(self) -> Option<&'static str> {
        match self {
            Self::MentionsMe => Some(words::MENTIONS_ME_SOON),
            Self::From | Self::In | Self::HasFile | Self::Date => None,
        }
    }

    /// The word it adds to the field (a value follows the colon, but for
    /// `has:file`).
    const fn word(self) -> &'static str {
        match self {
            Self::From => "from:",
            Self::In => "in:#",
            Self::HasFile => "has:file",
            Self::Date => "after:",
            Self::MentionsMe => "",
        }
    }

    /// Whether `term` (one word of the field) is this filter's.
    fn holds(self, term: &str) -> bool {
        let term = term.to_ascii_lowercase();
        match self {
            Self::From => term.starts_with("from:"),
            Self::In => term.starts_with("in:"),
            Self::HasFile => term == "has:file",
            Self::Date => term.starts_with("after:") || term.starts_with("before:"),
            Self::MentionsMe => false,
        }
    }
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
}

impl Search {
    /// The field's words.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The field now says `text`; true if that changed it. Nothing is
    /// asked (Enter searches); a rule shown for the old words goes.
    pub fn set_text(&mut self, text: &str) -> bool {
        if self.text == text {
            return false;
        }
        text.clone_into(&mut self.text);
        if self.asked.is_none() {
            self.problem = None;
        }
        true
    }

    /// Enter: the search to send for the field's words, or the rule they
    /// break (said under the field; nothing goes).
    ///
    /// # Errors
    /// The contract's words for the rule broken.
    pub fn submit(&mut self) -> Result<SearchQuery, String> {
        let query = SearchQuery {
            query: self.text.trim().to_owned(),
            ..SearchQuery::default()
        };
        if let Err(rule) = query.check() {
            self.problem = Some(rule.to_owned());
            self.asked = None;
            return Err(rule.to_owned());
        }
        self.problem = None;
        self.asked = Some(query.clone());
        Ok(query)
    }

    /// The next page's search, while the server has one and nothing is on
    /// its way.
    pub fn more(&mut self) -> Option<SearchQuery> {
        if self.asked.is_some() {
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
        self.hits.extend(hits.iter().map(Hit::of));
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
        true
    }

    /// A search (or a page) is on its way.
    #[must_use]
    pub const fn waiting(&self) -> bool {
        self.asked.is_some()
    }

    /// The server has another page of results.
    #[must_use]
    pub const fn has_more(&self) -> bool {
        self.next.is_some()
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

    /// The line where the results go when there are none: the hint before
    /// a search, or nothing found ("No results for …").
    #[must_use]
    pub fn empty_line(&self) -> Option<String> {
        if !self.hits.is_empty() || self.problem.is_some() || self.asked.is_some() {
            return None;
        }
        Some(match &self.searched {
            Some(searched) => words::no_results(searched),
            None => words::SEARCH_HINT.to_owned(),
        })
    }

    /// What a page that came says politely ("20 results so far").
    #[must_use]
    pub fn count_line(&self) -> Option<String> {
        (!self.hits.is_empty()).then(|| words::results(self.hits.len(), self.has_more()))
    }

    /// Whether `filter`'s word is in the field.
    #[must_use]
    pub fn is_on(&self, filter: Filter) -> bool {
        self.text.split_whitespace().any(|t| filter.holds(t))
    }

    /// The field's words with `filter`'s word taken away (it was on) or
    /// added at the end (it was off); the field takes them as typed.
    #[must_use]
    pub fn toggle(&self, filter: Filter) -> String {
        if filter.coming_soon().is_some() {
            return self.text.clone();
        }
        if self.is_on(filter) {
            let kept: Vec<&str> = self
                .text
                .split_whitespace()
                .filter(|t| !filter.holds(t))
                .collect();
            return kept.join(" ");
        }
        let text = self.text.trim_end();
        if text.is_empty() {
            filter.word().to_owned()
        } else {
            format!("{text} {}", filter.word())
        }
    }
}
