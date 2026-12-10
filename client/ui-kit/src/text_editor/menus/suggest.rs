//! The `/` and `@` lists' options and how typing filters them (ported from v1's
//! `menu::filter` and its field-driven `ListBox`). Focus stays in the editor while a list is
//! open, so the list is plain data here: the editor moves its highlight with ↑ ↓ and draws it
//! ([`super::popup`]). K15's list box keeps focus on itself, which is why it isn't used.

use gpui::SharedString;

use crate::focus::{Roving, Step};
use crate::icon::Icon;

/// One option of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub id: SharedString,
    pub label: SharedString,
    /// The line under the label (a person's username), which typing also finds.
    pub detail: Option<SharedString>,
    /// A command's description: under the label too, but typing doesn't find it (every
    /// command would match its common words).
    pub description: Option<SharedString>,
    /// A command's icon, in the row's icon column.
    pub icon: Option<Icon>,
    /// A custom command's glyph, in the icon column when it has no icon.
    pub glyph: Option<SharedString>,
    /// A command's shortcut id: its keys at the row's end.
    pub shortcut: Option<&'static str>,
    /// The heading it sits under (a command's group).
    pub group: Option<SharedString>,
    /// Other words that find it ("ul" for a bulleted list).
    pub keywords: Vec<SharedString>,
}

impl Choice {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: None,
            description: None,
            icon: None,
            glyph: None,
            shortcut: None,
            group: None,
            keywords: Vec::new(),
        }
    }

    /// How well `query` (lower case) finds it, lower is better: the label's start, a later
    /// word's start, a keyword, a word of the second line, anywhere in the label, then (for
    /// three letters or more) its letters in order.
    fn score(&self, query: &str) -> Option<u8> {
        let label = self.label.to_lowercase();
        let starts = |text: &str| {
            text.split(|c: char| !c.is_alphanumeric())
                .any(|w| w.starts_with(query))
        };
        if label.starts_with(query) {
            Some(0)
        } else if starts(&label) {
            Some(1)
        } else if self
            .keywords
            .iter()
            .any(|k| k.to_lowercase().starts_with(query))
        {
            Some(2)
        } else if self
            .detail
            .as_ref()
            .is_some_and(|d| starts(&d.to_lowercase()))
        {
            Some(3)
        } else if label.contains(query) {
            Some(4)
        } else if query.chars().count() >= 3 && subsequence(query, &label) {
            Some(5)
        } else {
            None
        }
    }
}

/// Whether the characters of `needle` appear in `hay` in order.
fn subsequence(needle: &str, hay: &str) -> bool {
    let mut hay = hay.chars();
    needle.chars().all(|c| hay.any(|h| h == c))
}

/// The options matching `query`, best first (ties keep their order); all of them for an empty
/// query.
pub(crate) fn filter(items: &[Choice], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let mut scored: Vec<(u8, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            if query.is_empty() {
                Some((0, i))
            } else {
                item.score(&query).map(|s| (s, i))
            }
        })
        .collect();
    scored.sort_unstable();
    scored.into_iter().map(|(_, i)| i).collect()
}

/// A filtered list with a highlighted option, driven by the editor that owns it.
#[derive(Clone, Debug)]
pub(crate) struct Suggest {
    items: Vec<Choice>,
    shown: Vec<usize>,
    roving: Roving,
    query: String,
}

impl Suggest {
    /// `items` filtered by `query`, the best match highlighted.
    pub fn new(items: Vec<Choice>, query: &str) -> Self {
        let mut list = Self {
            items,
            shown: Vec::new(),
            roving: Roving::new(0, true),
            query: String::new(),
        };
        list.refilter(query);
        list
    }

    /// New options (a mention search answered): the highlight stays on the same option while
    /// it is still there.
    pub fn set_items(&mut self, items: Vec<Choice>, query: &str) {
        let keep = self.active().map(|c| c.id.clone());
        self.items = items;
        self.refilter(query);
        if let Some(pos) = keep.and_then(|id| self.shown().position(|c| c.id == id)) {
            self.select(pos);
        }
    }

    /// Filters again for `query`; the best match is highlighted.
    pub fn set_query(&mut self, query: &str) {
        if query != self.query {
            self.refilter(query);
        }
    }

    fn refilter(&mut self, query: &str) {
        query.clone_into(&mut self.query);
        self.shown = filter(&self.items, query);
        self.roving = Roving::new(self.shown.len(), true);
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.shown.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    /// The options shown, in order.
    pub fn shown(&self) -> impl Iterator<Item = &Choice> {
        self.shown.iter().map(|&i| &self.items[i])
    }

    /// The highlighted option's place among those shown.
    pub const fn active_pos(&self) -> usize {
        self.roving.active()
    }

    pub fn active(&self) -> Option<&Choice> {
        self.shown.get(self.active_pos()).map(|&i| &self.items[i])
    }

    /// ↑ ↓ (wrapping), Home, End.
    pub fn step(&mut self, step: Step) {
        self.roving.step(step);
    }

    pub fn select(&mut self, pos: usize) {
        self.roving.select(pos);
    }

    /// Where option `pos` sits among the list's rows, a heading before each group counted:
    /// what scrolls it into view.
    pub fn row_of(&self, pos: usize) -> usize {
        let mut row = 0;
        let mut group: Option<&SharedString> = None;
        for (i, choice) in self.shown().enumerate() {
            if choice.group.is_some() && choice.group.as_ref() != group {
                group = choice.group.as_ref();
                row += 1;
            }
            if i == pos {
                break;
            }
            row += 1;
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<Choice> {
        let with = |id: &'static str, label: &'static str, keywords: &[&'static str]| Choice {
            keywords: keywords.iter().map(|&k| k.into()).collect(),
            ..Choice::new(id, label)
        };
        vec![
            with("text", "Text", &["paragraph", "plain"]),
            with("bullet", "Bulleted list", &["ul", "unordered"]),
            with("numbered", "Numbered list", &["ol", "ordered"]),
            with("quote", "Quote", &["blockquote"]),
            with("code", "Code block", &["pre", "snippet"]),
        ]
    }

    fn ids(items: &[Choice], query: &str) -> Vec<String> {
        filter(items, query)
            .into_iter()
            .map(|i| items[i].id.to_string())
            .collect()
    }

    #[test]
    fn filtering_ranks_prefixes_then_words_then_keywords() {
        let items = items();
        assert_eq!(
            ids(&items, ""),
            ["text", "bullet", "numbered", "quote", "code"]
        );
        assert_eq!(ids(&items, "q"), ["quote"]);
        assert_eq!(ids(&items, "list"), ["bullet", "numbered"], "a later word");
        assert_eq!(ids(&items, "ol"), ["numbered"], "a keyword");
        assert_eq!(ids(&items, "COD"), ["code"], "any case");
        assert_eq!(ids(&items, "cblk"), ["code"], "letters in order");
        assert!(ids(&items, "zzz").is_empty());
    }

    #[test]
    fn a_list_highlights_the_best_match_and_wraps() {
        let mut list = Suggest::new(items(), "");
        assert_eq!(list.len(), 5);
        assert_eq!(list.active().map(|c| &*c.id), Some("text"));
        list.step(Step::Prev);
        assert_eq!(list.active().map(|c| &*c.id), Some("code"), "wraps");
        list.set_query("li");
        assert_eq!(list.active().map(|c| &*c.id), Some("bullet"));
        list.step(Step::Next);
        assert_eq!(list.active().map(|c| &*c.id), Some("numbered"));
        // New results keep the highlighted option.
        list.set_items(items(), "li");
        assert_eq!(list.active().map(|c| &*c.id), Some("numbered"));
        list.set_query("nothing");
        assert!(list.is_empty() && list.active().is_none());
    }

    #[test]
    fn each_group_heading_counts_as_a_row() {
        let grouped = items()
            .into_iter()
            .enumerate()
            .map(|(i, c)| Choice {
                group: Some(if i < 3 { "Lists" } else { "Blocks" }.into()),
                ..c
            })
            .collect();
        let list = Suggest::new(grouped, "");
        assert_eq!(list.row_of(0), 1, "under the first heading");
        assert_eq!(list.row_of(2), 3);
        assert_eq!(list.row_of(3), 5, "past the second heading");
    }
}
