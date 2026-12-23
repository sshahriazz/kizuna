//! The picker's search (docs/04 §8.8.4 "Search"): it filters the local list as you type. It
//! matches the start of any word of an emoji's CLDR name and keywords, any of its shortcodes
//! (with or without colons) and its emoticons (`:)` finds 🙂); every word typed must match,
//! ignoring case. Results are ranked: an exact shortcode (or emoticon), then a name that starts
//! with the query, then a word of the name, then a keyword or shortcode; within a rank,
//! frequently used first, then the picker's order. An emoji listed in two groups is found once.

use std::collections::HashSet;
use std::sync::OnceLock;

use super::catalog::{Catalog, catalog};

/// How well an emoji matched (lower is better).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    ExactShortcode,
    NameStarts,
    NameWords,
    Other,
}

/// One emoji's searchable words, lower-cased once.
#[derive(Debug)]
struct Entry {
    name: String,
    name_words: Vec<String>,
    keywords: Vec<String>,
    /// Shortcodes without their colons (`party-popper`), and their parts.
    codes: Vec<String>,
    code_parts: Vec<String>,
    emoticons: Vec<String>,
}

/// Every base emoji's entry, in picker order; repeats of an emoji in a later group are `None`.
#[derive(Debug)]
pub struct SearchIndex {
    entries: Vec<Option<Entry>>,
}

/// The index of the build's catalog, made on first search.
#[must_use]
pub fn index() -> &'static SearchIndex {
    static INDEX: OnceLock<SearchIndex> = OnceLock::new();
    INDEX.get_or_init(|| SearchIndex::new(catalog()))
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '+' && c != '\'' && c != '’')
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn bare_code(code: &str) -> String {
    code.trim_matches(':').to_lowercase()
}

impl SearchIndex {
    /// The index of `catalog`.
    #[must_use]
    pub fn new(catalog: &Catalog) -> Self {
        let mut seen = HashSet::new();
        let entries = catalog
            .all()
            .iter()
            .map(|e| {
                if !seen.insert(e.text.clone()) {
                    return None;
                }
                let name = e.name.to_lowercase();
                let codes: Vec<String> = e.shortcodes.iter().map(|c| bare_code(c)).collect();
                Some(Entry {
                    name_words: words(&name),
                    keywords: e
                        .keywords
                        .iter()
                        .flat_map(|k| words(&k.to_lowercase()))
                        .collect(),
                    code_parts: codes.iter().flat_map(|c| words(c)).collect(),
                    codes,
                    emoticons: e.emoticons.iter().map(|m| m.to_lowercase()).collect(),
                    name,
                })
            })
            .collect();
        Self { entries }
    }

    /// The base emoji (its picker position) whose shortcode is exactly `code`, with or without
    /// its colons: what typing `:thumbs-up:` stands for.
    #[must_use]
    pub fn exact(&self, code: &str) -> Option<u32> {
        let code = bare_code(code);
        let found = |e: &Option<Entry>| e.as_ref().is_some_and(|e| e.codes.contains(&code));
        (!code.is_empty())
            .then(|| self.entries.iter().position(found))
            .flatten()
            .map(|i| i as u32)
    }

    /// The base emoji (picker positions) `query` finds, best first; `uses` gives an emoji's
    /// count in Frequently used (0 if it isn't there). Empty for an empty query.
    #[must_use]
    pub fn search(&self, query: &str, uses: impl Fn(u32) -> u32) -> Vec<u32> {
        let raw = query.trim().to_lowercase();
        if raw.is_empty() {
            return Vec::new();
        }
        let code = bare_code(&raw);
        let typed: Vec<String> = raw
            .split_whitespace()
            .map(|w| w.trim_matches(':').to_owned())
            .filter(|w| !w.is_empty())
            .collect();
        let mut found: Vec<(Rank, std::cmp::Reverse<u32>, u32)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                let entry = entry.as_ref()?;
                let rank = rank(entry, &raw, &code, &typed)?;
                let i = i as u32;
                Some((rank, std::cmp::Reverse(uses(i)), i))
            })
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, _, i)| i).collect()
    }
}

fn starts_any(words: &[String], typed: &str) -> bool {
    words.iter().any(|w| w.starts_with(typed))
}

/// How `entry` matches the query (`raw` as typed, lower-cased; `code` without colons; `typed`
/// its words without colons), or `None` if some word doesn't match.
fn rank(entry: &Entry, raw: &str, code: &str, typed: &[String]) -> Option<Rank> {
    if entry.emoticons.iter().any(|m| m == raw)
        || (!code.is_empty() && entry.codes.iter().any(|c| c == code))
    {
        return Some(Rank::ExactShortcode);
    }
    if typed.is_empty() {
        return None;
    }
    let every_word = typed.iter().all(|w| {
        starts_any(&entry.name_words, w)
            || starts_any(&entry.keywords, w)
            || entry.codes.iter().any(|c| c.starts_with(w.as_str()))
            || starts_any(&entry.code_parts, w)
            || entry.emoticons.iter().any(|m| m == w)
    });
    if !every_word {
        return None;
    }
    let joined = typed.join(" ");
    Some(if entry.name.starts_with(&joined) {
        Rank::NameStarts
    } else if typed.iter().all(|w| starts_any(&entry.name_words, w)) {
        Rank::NameWords
    } else {
        Rank::Other
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(found: &[u32]) -> Vec<&'static str> {
        found
            .iter()
            .filter_map(|i| catalog().base(*i))
            .map(|e| &*e.name)
            .collect()
    }

    fn find(query: &str) -> Vec<&'static str> {
        names(&index().search(query, |_| 0))
    }

    #[test]
    fn an_exact_shortcode_comes_first_with_or_without_colons() {
        for query in [
            ":party-popper:",
            "party-popper",
            ":party-popper",
            "PARTY-POPPER",
        ] {
            assert_eq!(find(query).first(), Some(&"party popper"), "{query}");
        }
        assert_eq!(find(":+1:").first(), Some(&"thumbs up"));
    }

    #[test]
    fn an_emoticon_finds_its_emoji() {
        assert_eq!(find(":)").first(), Some(&"slightly smiling face"));
        assert_eq!(find("<3").first(), Some(&"red heart"));
    }

    #[test]
    fn every_word_must_match_the_start_of_a_word() {
        let found = find("smiling eyes");
        assert!(
            found.contains(&"smiling face with smiling eyes"),
            "{found:?}"
        );
        assert!(
            !find("miling").contains(&"smiling face with smiling eyes"),
            "starts only"
        );
        assert!(find("smiling zzzzqx").is_empty(), "every word must match");
        assert!(find("   ").is_empty(), "no query, no results");
    }

    #[test]
    fn a_name_that_starts_with_the_query_beats_a_keyword() {
        let found = find("cat");
        assert!(
            found.first().is_some_and(|n| n.starts_with("cat")),
            "{found:?}"
        );
        let has_word = |n: &str| words(n).iter().any(|w| w.starts_with("cat"));
        let last_named = found
            .iter()
            .rposition(|n| n.starts_with("cat"))
            .expect("some");
        let first_keyword = found.iter().position(|n| !has_word(n));
        assert!(first_keyword.is_none_or(|k| k > last_named), "{found:?}");
    }

    #[test]
    fn frequently_used_wins_a_tie_and_repeats_are_found_once() {
        let heart = catalog().find("❤️").expect("the red heart");
        let super::super::catalog::Ref::Base(heart) = heart else {
            panic!("a base emoji");
        };
        let plain = index().search("heart", |_| 0);
        let used = index().search("heart", |i| u32::from(i == heart) * 9);
        assert_eq!(
            used.iter().filter(|i| **i == heart).count(),
            1,
            "found once"
        );
        let at = |list: &[u32]| list.iter().position(|i| *i == heart).expect("found");
        assert!(at(&used) <= at(&plain), "used often, it moves up its rank");
    }
}
