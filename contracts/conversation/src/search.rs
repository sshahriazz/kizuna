//! The quick switcher's channels (slice 12.1): the payloads of
//! `proto/kizuna/conversation/v1/search.proto` (the op table is there) and
//! the matching rules, the server's and any app's.

pub use super::generated::{ChannelMatches, SearchChannels};

/// `Command.type`: [`SearchChannels`] → [`ChannelMatches`].
pub const SEARCH_CHANNELS: &str = "conversation.search_channels";
/// [`ChannelMatches`] as the reply's `Any`.
pub const CHANNEL_MATCHES_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.ChannelMatches";

/// The longest query, in characters.
pub const SEARCH_QUERY_MAX: usize = 64;
/// Matches when the caller doesn't say.
pub const SEARCH_LIMIT_DEFAULT: u32 = 20;
/// At most this many matches.
pub const SEARCH_LIMIT_MAX: u32 = 50;
/// From this many letters (spaces aside) a query also matches names that
/// have its letters in order; shorter ones would match nearly anything.
pub const FUZZY_FROM: usize = 3;

/// Past [`SEARCH_QUERY_MAX`].
pub const SEARCH_TOO_LONG: &str = "Keep the search to 64 characters or fewer.";

/// A query as matched: trimmed, a leading `#` dropped, lower case; empty
/// finds nothing.
///
/// # Errors
/// [`SEARCH_TOO_LONG`].
pub fn query(raw: &str) -> Result<String, &'static str> {
    let q = raw.trim();
    if q.chars().count() > SEARCH_QUERY_MAX {
        return Err(SEARCH_TOO_LONG);
    }
    Ok(q.strip_prefix('#').unwrap_or(q).trim().to_lowercase())
}

/// Whether `query` (as [`query`] gives it) also matches by its letters in
/// order.
#[must_use]
pub fn fuzzy(query: &str) -> bool {
    letters(query).count() >= FUZZY_FROM
}

/// `query`'s characters but spaces, in order.
pub fn letters(query: &str) -> impl Iterator<Item = char> + '_ {
    query.chars().filter(|c| !c.is_whitespace())
}

/// How well `query` (as [`query`] gives it) matches a channel: lower is
/// better; `None`, not at all. 0: the name starts with it; 1: a word of
/// the name does; 2: a word of the topic does; 3: the name has it; 4: the
/// name has its letters in order ([`fuzzy`] queries only).
#[must_use]
pub fn rank(name: &str, topic: &str, query: &str) -> Option<u8> {
    if query.is_empty() {
        return None;
    }
    let name = name.to_lowercase();
    let word_starts = |text: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|w| w.starts_with(query))
    };
    if name.starts_with(query) {
        Some(0)
    } else if word_starts(&name) {
        Some(1)
    } else if word_starts(&topic.to_lowercase()) {
        Some(2)
    } else if name.contains(query) {
        Some(3)
    } else if fuzzy(query) && in_order(query, &name) {
        Some(4)
    } else {
        None
    }
}

/// Whether `query`'s letters appear in `name` in that order.
fn in_order(query: &str, name: &str) -> bool {
    let mut hay = name.chars();
    letters(query).all(|c| hay.any(|h| h == c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_rank_prefix_then_words_then_topic_then_anywhere_then_in_order() {
        assert_eq!(query("  #Dev "), Ok("dev".into()));
        assert_eq!(query(&"x".repeat(65)), Err(SEARCH_TOO_LONG));
        assert_eq!(rank("dev-ops", "", "dev"), Some(0));
        assert_eq!(rank("dev-ops", "", "ops"), Some(1));
        assert_eq!(rank("random", "Ops chatter", "ops"), Some(2));
        assert_eq!(rank("devops", "", "ops"), Some(3));
        assert_eq!(rank("dev-ops", "", "dvops"), Some(4));
        assert_eq!(rank("dev-ops", "", "dev ops"), Some(4), "spaces aside");
        assert_eq!(rank("dev-ops", "", "do"), None, "too short for in order");
        assert_eq!(rank("dev-ops", "", "spo"), None, "out of order");
        assert_eq!(rank("general", "", ""), None);
    }
}
