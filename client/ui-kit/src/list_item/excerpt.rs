//! A tall row's excerpt (docs/04 §9.9 "Search overlay"): a search result's words under its
//! label, the matched ones marked.

use std::ops::Range;

use gpui::SharedString;

use super::ListItem;

/// The excerpt's text and the byte ranges of its marked words.
pub(super) type Excerpt = (SharedString, Vec<Range<usize>>);

impl ListItem {
    /// A tall row's excerpt under its label (a search result's words): `small`, at most two
    /// lines, the words in `marks` (byte ranges of `text`, in order and apart) on
    /// `bg-highlight`. The row's composed name leaves it out: hand over one that says it
    /// ([`ListItem::accessible_name`]).
    #[must_use]
    pub fn excerpt(mut self, text: impl Into<SharedString>, marks: Vec<Range<usize>>) -> Self {
        self.excerpt = Some((text.into(), marks));
        self
    }
}
