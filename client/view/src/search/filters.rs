//! The search overlay's filters (docs/04 §9.9 "Search overlay") as words of
//! its field: `from:@mei`, `in:#design`, `has:link`, `after:2026-12-01`. A
//! chip and the field never disagree: what a chip shows is read from the
//! field, and picking writes the field.
//!
//! The words are taken apart as the contract's syntax does (spaces part
//! them, `"…"` is one phrase), so a filter's word inside a phrase is only
//! words, and changing a filter leaves the rest as typed.

use super::words;

/// A filter the overlay offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Filter {
    /// Whose messages: a picker.
    From,
    /// In which channel, or whose DM: a picker.
    In,
    /// When: a menu, and a calendar.
    Date,
    HasLink,
    HasFile,
    HasImage,
    /// In the "More filters" menu.
    HasPin,
    /// Coming soon: the server has no such filter yet.
    MentionsMe,
}

impl Filter {
    /// The chips, in order (the rest are in "More filters").
    pub const CHIPS: [Self; 7] = [
        Self::From,
        Self::In,
        Self::Date,
        Self::HasLink,
        Self::HasFile,
        Self::HasImage,
        Self::MentionsMe,
    ];

    /// Its label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::From => words::FROM,
            Self::In => words::IN,
            Self::Date => words::DATE,
            Self::HasLink => words::HAS_LINK,
            Self::HasFile => words::HAS_FILE,
            Self::HasImage => words::HAS_IMAGE,
            Self::HasPin => words::HAS_PIN,
            Self::MentionsMe => words::MENTIONS_ME,
        }
    }

    /// What a picker chip says while nothing is picked ("Anyone"); `None`:
    /// it isn't a picker, pressing it turns it on or off.
    #[must_use]
    pub const fn unset(self) -> Option<&'static str> {
        match self {
            Self::From => Some(words::ANYONE),
            Self::In => Some(words::ANY_CHANNEL),
            Self::Date => Some(words::ANY_TIME),
            _ => None,
        }
    }

    /// Why it can't be used yet (`None`: it can).
    #[must_use]
    pub const fn coming_soon(self) -> Option<&'static str> {
        match self {
            Self::MentionsMe => Some(words::MENTIONS_ME_SOON),
            _ => None,
        }
    }

    /// The whole word a toggle adds.
    const fn word(self) -> Option<&'static str> {
        match self {
            Self::HasLink => Some("has:link"),
            Self::HasFile => Some("has:file"),
            Self::HasImage => Some("has:image"),
            Self::HasPin => Some("has:pin"),
            _ => None,
        }
    }

    /// Whether `word` (one of the field's) is this filter's.
    fn holds(self, word: &str) -> bool {
        let word = word.to_lowercase();
        match self {
            Self::From => word.starts_with("from:"),
            Self::In => word.starts_with("in:"),
            Self::Date => word.starts_with("after:") || word.starts_with("before:"),
            _ => self.word() == Some(word.as_str()),
        }
    }
}

/// `text`'s words as typed: a phrase is one, with its quotes.
fn split(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut quoted = false;
    for (at, c) in text.char_indices() {
        if c == '"' {
            if quoted {
                out.extend(start.take().map(|s| &text[s..=at]));
            } else {
                out.extend(start.replace(at).map(|s| &text[s..at]));
            }
            quoted = !quoted;
        } else if c.is_whitespace() && !quoted {
            out.extend(start.take().map(|s| &text[s..at]));
        } else if start.is_none() {
            start = Some(at);
        }
    }
    out.extend(start.map(|s| &text[s..]));
    out
}

/// `filter`'s words in `text`, whole, as typed.
#[must_use]
pub fn said(text: &str, filter: Filter) -> Vec<&str> {
    split(text)
        .into_iter()
        .filter(|w| filter.holds(w))
        .collect()
}

/// What `filter`'s words in `text` say after their colon, in order; ones
/// that say nothing yet (`from:`, `in:#`) are left out.
#[must_use]
pub fn values(text: &str, filter: Filter) -> Vec<String> {
    said(text, filter)
        .into_iter()
        .filter_map(|w| w.split_once(':').map(|(_, value)| value))
        .filter(|v| !v.trim_matches(['@', '#']).is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether `text` holds a word of `filter`'s.
#[must_use]
pub fn is_on(text: &str, filter: Filter) -> bool {
    match filter.word() {
        Some(_) => !said(text, filter).is_empty(),
        None => !values(text, filter).is_empty(),
    }
}

/// `text` with `filter`'s words gone and `said` in their place, at its end
/// (none: the filter is off).
#[must_use]
pub fn with(text: &str, filter: Filter, said: &[String]) -> String {
    let mut kept: Vec<String> = split(text)
        .into_iter()
        .filter(|w| !filter.holds(w))
        .map(str::to_owned)
        .collect();
    if !said.is_empty()
        && let Some(last) = kept.last_mut()
        && last.starts_with('"')
        && (last.len() == 1 || !last.ends_with('"'))
    {
        // An open phrase would take the filter's word into itself.
        last.push('"');
    }
    kept.extend(said.iter().cloned());
    kept.join(" ")
}

/// `text` with toggle `filter` turned on, or off if it was on. A picker's
/// and one coming soon leave it as it is.
#[must_use]
pub fn toggled(text: &str, filter: Filter) -> String {
    match filter.word() {
        None => text.to_owned(),
        Some(_) if is_on(text, filter) => with(text, filter, &[]),
        Some(word) => with(text, filter, &[word.to_owned()]),
    }
}

/// Every filter the field can hold.
const ALL: [Filter; 7] = [
    Filter::From,
    Filter::In,
    Filter::Date,
    Filter::HasLink,
    Filter::HasFile,
    Filter::HasImage,
    Filter::HasPin,
];

/// Whether `text` holds any filter.
#[must_use]
pub fn any_on(text: &str) -> bool {
    ALL.into_iter().any(|f| is_on(text, f))
}

/// `text` with every filter gone: the words alone.
#[must_use]
pub fn cleared(text: &str) -> String {
    ALL.into_iter()
        .fold(text.to_owned(), |text, f| with(&text, f, &[]))
}

/// Whether `text` is filters alone: nothing to find in the messages'
/// words.
#[must_use]
pub fn only_filters(text: &str) -> bool {
    any_on(text) && cleared(text).is_empty()
}

/// Whether `text` ends in a filter still being typed (`from:`, `has:`,
/// `in:#`): not yet a search, though its other words are one.
#[must_use]
pub fn unfinished(text: &str) -> bool {
    let Some(last) = split(text).pop() else {
        return false;
    };
    let Some((key, value)) = last.split_once(':') else {
        return false;
    };
    let key = key.to_lowercase();
    ["from", "in", "has", "after", "before"].contains(&key.as_str())
        && value.trim_matches(['@', '#']).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_parted_as_the_server_does() {
        assert_eq!(
            split(r#" rail  "side  bar" from:@mei x"y z"#),
            ["rail", r#""side  bar""#, "from:@mei", "x", r#""y z"#]
        );
        // In a phrase, a filter's word is only words.
        assert!(!is_on(r#""has:link please""#, Filter::HasLink));
        assert!(is_on("HAS:Link", Filter::HasLink));
    }

    #[test]
    fn a_picker_s_words_are_replaced_and_the_rest_stays_as_typed() {
        let text = r#"rail from:@mei "side  bar" from:@zoe"#;
        assert_eq!(values(text, Filter::From), ["@mei", "@zoe"]);
        assert_eq!(
            with(text, Filter::From, &["from:me".into()]),
            r#"rail "side  bar" from:me"#
        );
        assert_eq!(with(text, Filter::From, &[]), r#"rail "side  bar""#);
        // An open phrase is closed first.
        assert_eq!(
            with(r#"rail "side"#, Filter::In, &["in:#design".into()]),
            r#"rail "side" in:#design"#
        );
        assert_eq!(with(r#"""#, Filter::In, &["in:#a".into()]), r#""" in:#a"#);
    }

    #[test]
    fn a_toggle_turns_on_and_off_and_clearing_leaves_the_words() {
        assert_eq!(toggled("rail", Filter::HasImage), "rail has:image");
        assert_eq!(toggled("rail has:image", Filter::HasImage), "rail");
        assert_eq!(toggled("rail", Filter::MentionsMe), "rail");
        let text = "rail in:#design has:pin before:2026-12-01";
        assert!(any_on(text));
        assert_eq!(cleared(text), "rail");
        assert!(!only_filters(text));
        assert!(only_filters("has:pin"));
        assert!(!only_filters(""));
    }

    #[test]
    fn a_filter_being_typed_is_not_one_yet() {
        for text in ["rail from:", "in:#", "in:@", "has:", "rail After:"] {
            assert!(unfinished(text), "{text}");
        }
        for text in ["rail", "from:@m", "from: rail", "https:", ""] {
            assert!(!unfinished(text), "{text}");
        }
        assert!(!is_on("from:", Filter::From), "nobody said yet");
    }
}
