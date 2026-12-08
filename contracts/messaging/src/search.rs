//! Message search (slice 12.2): the command's name and answer, the query
//! syntax, and how a match is found and highlighted in a message's words.
//! The server and the apps share these, so a snippet the apps highlight
//! from a cached message agrees with the server's.
//!
//! - **Query:** words, `"quoted phrases"` and filters: `from:@username`
//!   (or `from:me`), `in:#channel` (or a group DM's name), `in:@username`
//!   (the DM with that person), `has:file|link|image|pin`,
//!   `before:YYYY-MM-DD` and `after:YYYY-MM-DD` (UTC days, each excluding
//!   the day named). Anything else with a colon (`12:30`, a link) is words.
//! - **Words** are runs of letters and digits (an apostrophe inside one
//!   stays), compared ignoring case, as the index splits them; each Han
//!   ideograph and each hiragana is a word of its own (as the index's
//!   standard tokenizer splits Chinese and Japanese).
//! - **Typo tolerance:** a word matches one within 1 edit (3 to 5
//!   letters) or 2 edits (6 or more), the first letter right; a swap of
//!   two letters is one edit. The index searches the same way.
//! - **Prefixes:** a word of [`PREFIX_MIN`] letters or more also matches
//!   the words it begins (`plan`: `planning`), so a search finds what is
//!   still being typed.

pub use super::generated::{Highlight, MessageHit, MessageMatches, SearchMessages};

/// `Command.type`: [`SearchMessages`] → [`MessageMatches`].
pub const SEARCH_MESSAGES: &str = "messaging.search_messages";
/// [`MessageMatches`] as the reply's `Any`.
pub const MESSAGE_MATCHES_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.MessageMatches";

/// The longest query, in characters.
pub const QUERY_MAX: usize = 256;
/// The most words, phrases and filters in one query.
pub const TERMS_MAX: usize = 16;
/// One page when the limit isn't given.
pub const LIMIT_DEFAULT: u32 = 20;
/// The most one page holds.
pub const LIMIT_MAX: u32 = 50;
/// How deep pages go: results past this many aren't served.
pub const RESULTS_MAX: u32 = 500;
/// A query word this long or longer also matches the words it begins.
pub const PREFIX_MIN: usize = 3;
/// About how long a snippet is, in characters.
pub const SNIPPET_CHARS: usize = 200;

pub const QUERY_TOO_LONG: &str = "Search for at most 256 characters.";
pub const TOO_MANY_TERMS: &str = "Search for at most 16 words and filters at once.";
pub const NOTHING_TO_FIND: &str = "Type something to search for.";
pub const BAD_DATE: &str = "Write dates like before:2026-12-31.";
pub const BAD_HAS: &str = "has: takes file, link, image or pin.";
pub const BAD_CURSOR: &str = "That page of results is no longer there. Search again.";
/// The index is down or not set up.
pub const SEARCH_DOWN: &str = "Search isn't available right now. Try again in a minute.";

/// A `has:` filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Has {
    File,
    Link,
    Image,
    Pin,
}

impl Has {
    /// Its name in the query and in the index.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Link => "link",
            Self::Image => "image",
            Self::Pin => "pin",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        [Self::File, Self::Link, Self::Image, Self::Pin]
            .into_iter()
            .find(|h| h.name() == s)
    }
}

/// A query taken apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// Words, lower case, each to be found (typos allowed).
    pub words: Vec<String>,
    /// Phrases, each a run of lower-case words to be found in order.
    pub phrases: Vec<Vec<String>>,
    /// `from:` usernames, lower case, without `@` (`me`: the caller).
    pub from: Vec<String>,
    /// `in:` channel names, lower case, without `#`; `@username` (the `@`
    /// kept): the DM with that person.
    pub channels: Vec<String>,
    pub has: Vec<Has>,
    /// Sent at or after this (ms since the epoch, UTC).
    pub after_ms: Option<i64>,
    /// Sent before this.
    pub before_ms: Option<i64>,
}

impl Query {
    /// Whether it asks for any words.
    #[must_use]
    pub fn has_text(&self) -> bool {
        !self.words.is_empty() || !self.phrases.is_empty()
    }

    fn terms(&self) -> usize {
        self.words.len()
            + self.phrases.len()
            + self.from.len()
            + self.channels.len()
            + self.has.len()
            + usize::from(self.after_ms.is_some())
            + usize::from(self.before_ms.is_some())
    }
}

/// Takes `query` apart.
///
/// # Errors
/// [`QUERY_TOO_LONG`], [`TOO_MANY_TERMS`], [`NOTHING_TO_FIND`],
/// [`BAD_DATE`], [`BAD_HAS`].
pub fn parse(query: &str) -> Result<Query, &'static str> {
    if query.chars().count() > QUERY_MAX {
        return Err(QUERY_TOO_LONG);
    }
    let mut q = Query::default();
    for token in tokens(query) {
        match token {
            Token::Phrase(p) => {
                let words = words(&p);
                match words.len() {
                    0 => {}
                    1 => q.words.extend(words),
                    _ => q.phrases.push(words),
                }
            }
            Token::Bare(t) => filter_or_words(&mut q, &t)?,
        }
    }
    for list in [&mut q.words, &mut q.from, &mut q.channels] {
        dedup(list);
    }
    q.phrases.dedup();
    q.has.dedup();
    if q.terms() == 0 {
        return Err(NOTHING_TO_FIND);
    }
    if q.terms() > TERMS_MAX {
        return Err(TOO_MANY_TERMS);
    }
    Ok(q)
}

fn dedup(list: &mut Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    list.retain(|w| seen.insert(w.clone()));
}

fn filter_or_words(q: &mut Query, token: &str) -> Result<(), &'static str> {
    let lower = token.to_lowercase();
    let Some((key, value)) = lower.split_once(':') else {
        q.words.extend(words(&lower));
        return Ok(());
    };
    match key {
        "from" => {
            let name = value.trim_start_matches('@');
            if !name.is_empty() {
                q.from.push(name.to_owned());
            }
        }
        "in" => {
            let name = value.trim_start_matches('#');
            if !name.is_empty() && name != "@" {
                q.channels.push(name.to_owned());
            }
        }
        "has" => q.has.push(Has::parse(value).ok_or(BAD_HAS)?),
        "after" => {
            let day = day_ms(value).ok_or(BAD_DATE)?;
            q.after_ms = Some(day + DAY_MS);
        }
        "before" => q.before_ms = Some(day_ms(value).ok_or(BAD_DATE)?),
        _ => q.words.extend(words(&lower)),
    }
    Ok(())
}

enum Token {
    Bare(String),
    Phrase(String),
}

/// Space-separated tokens; `"…"` is one phrase (to the end if unclosed).
fn tokens(query: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in query.chars() {
        match c {
            '"' if quoted => {
                out.push(Token::Phrase(std::mem::take(&mut current)));
                quoted = false;
            }
            '"' => {
                if !current.is_empty() {
                    out.push(Token::Bare(std::mem::take(&mut current)));
                }
                quoted = true;
            }
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    out.push(Token::Bare(std::mem::take(&mut current)));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(if quoted {
            Token::Phrase(current)
        } else {
            Token::Bare(current)
        });
    }
    out
}

/// Whether `c` is part of a word (an apostrophe only inside one).
fn word_char(c: char) -> bool {
    c.is_alphanumeric()
}

/// Whether `c` is a word by itself: a Han ideograph or a hiragana, which
/// the standard tokenizer (Unicode word breaks) takes one at a time.
fn alone(c: char) -> bool {
    matches!(u32::from(c),
        0x3040..=0x309F          // hiragana
        | 0x3400..=0x4DBF        // CJK extension A
        | 0x4E00..=0x9FFF        // CJK unified ideographs
        | 0xF900..=0xFAFF        // CJK compatibility ideographs
        | 0x2_0000..=0x3_134F    // CJK extensions B to G
    )
}

/// `text`'s words: (start, end) in characters, and the word in lower case.
fn spans(text: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !word_char(chars[i]) {
            i += 1;
            continue;
        }
        let start = i;
        if alone(chars[i]) {
            i += 1;
        } else {
            while i < chars.len()
                && !alone(chars[i])
                && (word_char(chars[i])
                    || (matches!(chars[i], '\'' | '’')
                        && chars
                            .get(i + 1)
                            .is_some_and(|c| word_char(*c) && !alone(*c))))
            {
                i += 1;
            }
        }
        let word: String = chars[start..i].iter().collect();
        out.push((start, i, word.to_lowercase()));
    }
    out
}

/// `text`'s words in lower case, as the index splits them.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    spans(text).into_iter().map(|(_, _, w)| w).collect()
}

/// The edits a word of `len` characters may be off by.
#[must_use]
pub const fn typos_allowed(len: usize) -> usize {
    match len {
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    }
}

/// Whether `word` (lower case) matches the query word `term`: the same,
/// begun by it (a `term` of [`PREFIX_MIN`] letters or more), or within
/// [`typos_allowed`] edits with the first letter right.
#[must_use]
pub fn matches(word: &str, term: &str) -> bool {
    if word == term || (term.chars().count() >= PREFIX_MIN && word.starts_with(term)) {
        return true;
    }
    let (w, t): (Vec<char>, Vec<char>) = (word.chars().collect(), term.chars().collect());
    let allowed = typos_allowed(t.len());
    allowed > 0
        && w.first() == t.first()
        && w.len().abs_diff(t.len()) <= allowed
        && edits(&w, &t) <= allowed
}

/// Edits from `a` to `b` (insert, delete, change, swap two neighbours).
fn edits(a: &[char], b: &[char]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[n][m]
}

/// The parts of `text` that `query` matches: (start, end) in characters,
/// in order, not overlapping.
#[must_use]
pub fn matched(text: &str, query: &Query) -> Vec<(usize, usize)> {
    let spans = spans(text);
    let mut out: Vec<(usize, usize)> = spans
        .iter()
        .filter(|(_, _, w)| query.words.iter().any(|t| matches(w, t)))
        .map(|(s, e, _)| (*s, *e))
        .collect();
    for phrase in &query.phrases {
        for at in spans.windows(phrase.len()) {
            if at.iter().zip(phrase).all(|((_, _, w), p)| w == p) {
                out.push((at[0].0, at[at.len() - 1].1));
            }
        }
    }
    out.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(out.len());
    for (s, e) in out {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    merged
}

/// Up to about [`SNIPPET_CHARS`] of `text` around its first match (on
/// one line, `…` where cut), and the matches in it.
#[must_use]
pub fn snippet(text: &str, query: &Query) -> (String, Vec<Highlight>) {
    let chars: Vec<char> = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    let found = matched(text, query);
    let (mut start, mut end) = (0, chars.len());
    if chars.len() > SNIPPET_CHARS {
        let first = found.first().map_or(0, |m| m.0);
        start = first.saturating_sub(SNIPPET_CHARS / 5);
        // Back to the start of a word (at most 20 characters more).
        let floor = start.saturating_sub(20);
        while start > floor && !chars[start - 1].is_whitespace() {
            start -= 1;
        }
        end = (start + SNIPPET_CHARS).min(chars.len());
        if end == chars.len() {
            start = end.saturating_sub(SNIPPET_CHARS);
        }
    }
    let lead = usize::from(start > 0);
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(&chars[start..end]);
    if end < chars.len() {
        out.push('…');
    }
    let highlights = found
        .into_iter()
        .filter(|(s, e)| *e > start && *s < end)
        .map(|(s, e)| Highlight {
            start: u32::try_from(s.max(start) - start + lead).unwrap_or(u32::MAX),
            end: u32::try_from(e.min(end) - start + lead).unwrap_or(u32::MAX),
        })
        .collect();
    (out, highlights)
}

const DAY_MS: i64 = 86_400_000;

/// The start of UTC day `YYYY-MM-DD` in ms since the epoch.
#[must_use]
pub fn day_ms(day: &str) -> Option<i64> {
    let mut parts = day.splitn(3, '-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if y.len() != 4 || m.len() != 2 || d.len() != 2 {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let in_month = *month_days.get(usize::try_from(m - 1).ok()?)?;
    if !(1..=in_month).contains(&d) {
        return None;
    }
    // Days from the civil date (H. Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * DAY_MS)
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
