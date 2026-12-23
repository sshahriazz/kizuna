//! What a screen reader hears for a row (docs/04 §11.3): its name, then what its marks show,
//! as words ("launch-plan, private, 2 mentions"). Colour and weight are never the only signal
//! (§11.1): the name says unread, the exact mention count (a badge shows "99+") and muted.
//!
//! A row with nothing to add is named by its label as it is, with no allocation; a row with
//! marks composes its name when it draws. A view model that keeps its rows' text (the
//! sidebar's) can compose it once with [`accessible_name`] and hand it over
//! (`ListItem::accessible_name`), so a redraw composes nothing.

use gpui::SharedString;

/// What a row's marks say (docs/04 §9.5 "Channel row states").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Marks {
    /// New messages not read yet: a nav row's label at its unread weight; the unread dot at the
    /// end of other rows. Heard as "unread".
    pub unread: bool,
    /// Mentions of you (and anything waiting on you): a count badge, heard with its exact count.
    pub mentions: u32,
    /// Muted: `text-muted`, `bell-off` at the end, heard as "muted".
    pub muted: bool,
    /// Private: its glyph (or the lock after a private forum's name) shows it; heard as
    /// "private".
    pub private: bool,
}

impl Marks {
    /// Drawn as unread (`text-primary` at the unread weight): unread or mentioned, unless muted
    /// (a muted row stays `text-muted` at the plain weight, §9.5).
    #[must_use]
    pub const fn strong(self) -> bool {
        (self.unread || self.mentions > 0) && !self.muted
    }

    /// Nothing to say.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        !self.unread && self.mentions == 0 && !self.muted && !self.private
    }
}

/// A row's accessible name: `label`, then `detail` (a line row's second text, a tall row's
/// line), then its marks, then `end` (a time, a plain count): "launch-plan, private,
/// 2 mentions", "Inbox, 3", "random, muted". A mention count is exact (the badge stops at
/// "99+"); a row with mentions isn't also called unread, and a muted one isn't either.
#[must_use]
pub fn accessible_name(
    label: &SharedString,
    detail: Option<&str>,
    marks: Marks,
    end: Option<&str>,
) -> SharedString {
    let detail = detail.filter(|d| !d.is_empty());
    if detail.is_none() && end.is_none() && marks.is_empty() {
        return label.clone();
    }
    let mut name = String::with_capacity(label.len() + 32);
    name.push_str(label);
    let mut add = |part: &str| {
        name.push_str(", ");
        name.push_str(part);
    };
    if let Some(detail) = detail {
        add(detail);
    }
    if marks.private {
        add("private");
    }
    match marks.mentions {
        0 if marks.unread && !marks.muted => add("unread"),
        0 => {}
        1 => add("1 mention"),
        n => add(&format!("{n} mentions")),
    }
    if marks.muted {
        add("muted");
    }
    if let Some(end) = end {
        add(end);
    }
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(label: &'static str, detail: Option<&str>, marks: Marks, end: Option<&str>) -> String {
        accessible_name(&SharedString::new_static(label), detail, marks, end).to_string()
    }

    #[test]
    fn a_plain_row_is_its_label() {
        assert_eq!(named("general", None, Marks::default(), None), "general");
    }

    #[test]
    fn marks_are_heard_in_order_with_exact_counts() {
        let private = Marks {
            private: true,
            mentions: 2,
            unread: true,
            ..Marks::default()
        };
        assert_eq!(
            named("launch-plan", None, private, None),
            "launch-plan, private, 2 mentions",
            "mentioned: the count, not also 'unread' (docs/04 §11.3)"
        );
        let many = Marks {
            mentions: 1_234,
            ..Marks::default()
        };
        assert_eq!(named("design", None, many, None), "design, 1234 mentions");
        let one = Marks {
            mentions: 1,
            ..Marks::default()
        };
        assert_eq!(named("design", None, one, None), "design, 1 mention");
        let unread = Marks {
            unread: true,
            ..Marks::default()
        };
        assert_eq!(named("design", None, unread, None), "design, unread");
    }

    #[test]
    fn muted_rows_say_muted_and_not_unread_but_keep_their_mentions() {
        let muted = Marks {
            unread: true,
            muted: true,
            ..Marks::default()
        };
        assert_eq!(named("random", None, muted, None), "random, muted");
        assert!(!muted.strong(), "drawn plain");
        let mentioned = Marks {
            mentions: 3,
            ..muted
        };
        assert_eq!(
            named("random", None, mentioned, None),
            "random, 3 mentions, muted"
        );
        assert!(!mentioned.strong());
    }

    #[test]
    fn detail_and_end_follow_the_label() {
        assert_eq!(
            named("Mei Chen", Some("Product design"), Marks::default(), None),
            "Mei Chen, Product design"
        );
        assert_eq!(
            named("Anyone", Some(""), Marks::default(), None),
            "Anyone",
            "no words, no comma"
        );
        assert_eq!(
            named("Inbox", None, Marks::default(), Some("3")),
            "Inbox, 3"
        );
    }
}
