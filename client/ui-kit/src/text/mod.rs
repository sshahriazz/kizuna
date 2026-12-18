//! Text roles (docs/04 §9.10 "Text roles"): what a run of text *is*, never its size and colour,
//! so a screen asks for "muted" and every identity draws its own `small` in `text-muted`.
//!
//! | Role | Type (§3.2) and colour |
//! |---|---|
//! | [`strong`] | `body-strong`, `text-primary` |
//! | [`secondary`] | `small`, `text-secondary` |
//! | [`muted`] | `small`, `text-muted` |
//! | [`caption`] | `caption`, `text-muted` |
//! | [`mono`] | `code`, `text-primary` |
//! | [`meta`] | parts joined by " · ", muted, truncating |
//! | [`two_lines`] | strong over secondary, both truncating |
//! | [`toned`] | `caption` in a tone's `-text` (queued, failed, over a limit) |
//! | [`name`] | a row's name in `label`: unread `text-primary` at `label`'s unread weight, dimmed `text-muted` |
//! | [`marked`] | text whose matched words sit on `bg-highlight` (a search result's excerpt) |
//!
//! Plain text is not in the accessibility tree (§11.3): [`Text::readable`] makes any role a
//! `Label` a screen reader reads on its own, named by its text (or by [`Text::spoken`] words,
//! when a symbol should be heard as a word). Text wraps at word boundaries; a single-line label
//! [`truncate`](Text::truncate)s at the end, a file name in the
//! [`middle`](Text::truncate_middle), a preview [`clamp`](Text::clamp)s to a few lines (§3.5).
//! GPUI's text layout does the cutting, so grapheme clusters stay whole; the full text stays
//! the accessible name. Quotes, code blocks and key caps are their own components (§9.3, 9.6,
//! 9.7).

mod preview;

use std::ops::Range;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, ElementId, HighlightStyle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledText, Window, div,
};

use crate::theme::Tone;
use crate::typography::TypeStyle;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What a run of text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// A title in a row or a card: `body-strong`, `text-primary`.
    Strong,
    /// Detail that still carries meaning (a last message, a file's details): `small`,
    /// `text-secondary`.
    Secondary,
    /// Help and quiet detail: `small`, `text-muted`.
    Muted,
    /// The smallest text people read (times, counts): `caption`, `text-muted`.
    Caption,
    /// Codes, ids, keys typed out (`kz-Q4mR`): `code`, `text-primary`.
    Mono,
    /// A state said in a tone's colour (queued, failed, over a limit): `caption`.
    Toned(Tone),
    /// A row's name (a channel, a person, a result): `label`, standing out or stepping back.
    Name(Emphasis),
    /// Where something is, over it (a thread card's "#design"): `caption-category`,
    /// `text-secondary`.
    Place,
    /// A thread's replies said after its faces ("12 replies · last 3 min ago"):
    /// `small-thread`, `accent-text`.
    Thread,
}

/// How a row's name stands out (docs/04 §9.10, *Name emphasis*).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Emphasis {
    /// In the row's own colour.
    #[default]
    Normal,
    /// Something new in it (an unread channel or DM): `text-primary` at `label`'s unread weight.
    Unread,
    /// Quiet (a muted channel, someone offline): `text-muted`.
    Dimmed,
}

impl TextRole {
    /// The role's type style and colour; `None` keeps the colour the text inherits.
    #[must_use]
    pub fn style(self, theme: &Theme) -> (&TypeStyle, Option<Hsla>) {
        let (t, c) = (&theme.text, &theme.colors);
        match self {
            Self::Strong => (&t.body_strong, Some(c.text_primary)),
            Self::Secondary => (&t.small, Some(c.text_secondary)),
            Self::Muted => (&t.small, Some(c.text_muted)),
            Self::Caption => (&t.caption, Some(c.text_muted)),
            Self::Mono => (&t.code, Some(c.text_primary)),
            Self::Toned(tone) => (&t.caption, Some(theme.tone(tone).text)),
            Self::Name(Emphasis::Normal) => (&t.label, None),
            Self::Name(Emphasis::Unread) => (&t.label_unread, Some(c.text_primary)),
            Self::Name(Emphasis::Dimmed) => (&t.label, Some(c.text_muted)),
            Self::Place => (&t.caption_category, Some(c.text_secondary)),
            Self::Thread => (&t.small_thread, Some(c.accent_text)),
        }
    }
}

/// When the text is longer than its room (docs/04 §3.5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Overflow {
    /// Wraps at word boundaries (long runs break between characters).
    #[default]
    Wrap,
    /// One line, ending in "…".
    End,
    /// One line, "…" in the middle, so a file's extension stays.
    Middle,
    /// At most this many lines, the last ending in "…".
    Lines(usize),
}

/// A run of text in a role. Build it with [`text`] or a role's own function ([`strong`],
/// [`muted`]…).
#[derive(IntoElement)]
pub struct Text {
    content: SharedString,
    role: TextRole,
    overflow: Overflow,
    readable: Option<ElementId>,
    spoken: Option<SharedString>,
}

/// `content` in `role`.
#[must_use]
pub fn text(role: TextRole, content: impl Into<SharedString>) -> Text {
    Text {
        content: content.into(),
        role,
        overflow: Overflow::Wrap,
        readable: None,
        spoken: None,
    }
}

/// A title in a row or a card.
#[must_use]
pub fn strong(content: impl Into<SharedString>) -> Text {
    text(TextRole::Strong, content)
}

/// Detail that still carries meaning.
#[must_use]
pub fn secondary(content: impl Into<SharedString>) -> Text {
    text(TextRole::Secondary, content)
}

/// Help and quiet detail.
#[must_use]
pub fn muted(content: impl Into<SharedString>) -> Text {
    text(TextRole::Muted, content)
}

/// The smallest text people read: times, counts.
#[must_use]
pub fn caption(content: impl Into<SharedString>) -> Text {
    text(TextRole::Caption, content)
}

/// Codes, ids and keys, in the code face.
#[must_use]
pub fn mono(content: impl Into<SharedString>) -> Text {
    text(TextRole::Mono, content)
}

/// A state in `tone`'s colour (queued, failed, over a limit). Pair it with a live region when
/// it changes on its own (K19); its icon comes with the icon element (K10).
#[must_use]
pub fn toned(tone: Tone, content: impl Into<SharedString>) -> Text {
    text(TextRole::Toned(tone), content)
}

/// A row's name, standing out when `emphasis` says so; it truncates at the end.
#[must_use]
pub fn name(content: impl Into<SharedString>, emphasis: Emphasis) -> Text {
    text(TextRole::Name(emphasis), content).truncate()
}

/// The non-empty `parts` joined by " · ", as muted text that truncates ("Mac · Lisbon · now").
#[must_use]
pub fn meta<S: Into<SharedString>>(parts: impl IntoIterator<Item = S>) -> Text {
    let line = parts
        .into_iter()
        .map(Into::into)
        .filter(|part: &SharedString| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    muted(line).truncate()
}

/// A [`strong`] title over a [`secondary`] line, both truncating, taking the room left in a
/// row.
#[must_use]
pub fn two_lines(title: impl Into<SharedString>, detail: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(strong(title).truncate())
        .child(secondary(detail).truncate())
}

impl Text {
    /// One line, ending in "…" when it doesn't fit: labels, names, titles in rows.
    #[must_use]
    pub const fn truncate(mut self) -> Self {
        self.overflow = Overflow::End;
        self
    }

    /// One line with "…" in the middle, so the end stays: file names (`spacing-au…dit.pdf`).
    #[must_use]
    pub const fn truncate_middle(mut self) -> Self {
        self.overflow = Overflow::Middle;
        self
    }

    /// At most `lines` lines, the last ending in "…": previews and excerpts.
    #[must_use]
    pub const fn clamp(mut self, lines: usize) -> Self {
        self.overflow = Overflow::Lines(lines);
        self
    }

    /// Read by a screen reader on its own: a `Label` named by the text, with element `id`
    /// (unique among the ids under its nearest ancestor that has one). For text that isn't
    /// already the name of what holds it.
    #[must_use]
    pub fn readable(mut self, id: impl Into<ElementId>) -> Self {
        self.readable = Some(id.into());
        self
    }

    /// As [`Text::readable`], heard as `words` (a symbol read as a word: "✓" as "ok").
    #[must_use]
    pub fn spoken(mut self, id: impl Into<ElementId>, words: impl Into<SharedString>) -> Self {
        self.readable = Some(id.into());
        self.spoken = Some(words.into());
        self
    }
}

impl RenderOnce for Text {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (style, colour) = self.role.style(theme);
        let el = div()
            .type_style(style)
            .when_some(colour, |el, colour| el.text_color(colour));
        let el = match self.overflow {
            Overflow::Wrap => el,
            Overflow::End => el.min_w_0().truncate(),
            Overflow::Middle => el
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle(),
            Overflow::Lines(lines) => el.min_w_0().line_clamp(lines).text_ellipsis(),
        }
        .child(self.content.clone());
        match self.readable {
            Some(id) => el
                .id(id)
                .role(Role::Label)
                .aria_label(self.spoken.unwrap_or(self.content))
                .into_any_element(),
            None => el.into_any_element(),
        }
    }
}

/// `content` with the words at `marks` (byte ranges of it, in order and apart) on
/// `bg-highlight`: a search result's matched words (docs/04 §9.9 "Search overlay"). Ranges
/// that aren't whole characters of it are left out. GPUI paints a run's background square: the
/// marks don't take `radius-xs`.
#[must_use]
pub fn marked(
    content: impl Into<SharedString>,
    marks: &[Range<usize>],
    theme: &Theme,
) -> StyledText {
    let content = content.into();
    let style = HighlightStyle {
        background_color: Some(theme.colors.bg_highlight),
        ..HighlightStyle::default()
    };
    let whole = |r: &&Range<usize>| {
        r.start < r.end
            && r.end <= content.len()
            && content.is_char_boundary(r.start)
            && content.is_char_boundary(r.end)
    };
    let runs: Vec<(Range<usize>, HighlightStyle)> = marks
        .iter()
        .filter(whole)
        .map(|r| (r.clone(), style))
        .collect();
    StyledText::new(content).with_highlights(runs)
}

/// `n` with its thousands grouped ("1,284"): a count in full, as a pane header shows it and
/// screen readers hear a reaction's. The one place the kit groups digits.
#[must_use]
pub(crate) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn counts_group_their_thousands() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1284), "1,284");
        assert_eq!(grouped(1_000_000), "1,000,000");
    }

    #[test]
    fn roles_name_what_text_is_and_the_theme_draws_it() {
        for identity in Identity::ALL {
            let theme = Theme::new(identity, Variant::Dark, Density::Comfortable, 1.0);
            let (t, c) = (&theme.text, &theme.colors);
            let style = |role: TextRole| role.style(&theme);
            assert_eq!(
                style(TextRole::Strong),
                (&t.body_strong, Some(c.text_primary))
            );
            assert_eq!(
                style(TextRole::Secondary),
                (&t.small, Some(c.text_secondary))
            );
            assert_eq!(style(TextRole::Muted), (&t.small, Some(c.text_muted)));
            assert_eq!(style(TextRole::Caption), (&t.caption, Some(c.text_muted)));
            assert_eq!(style(TextRole::Mono), (&t.code, Some(c.text_primary)));
            assert_eq!(
                style(TextRole::Toned(Tone::Danger)),
                (&t.caption, Some(c.danger_text))
            );
            assert_eq!(style(TextRole::Name(Emphasis::Normal)), (&t.label, None));
            assert_eq!(
                style(TextRole::Name(Emphasis::Unread)),
                (&t.label_unread, Some(c.text_primary))
            );
            assert_eq!(
                style(TextRole::Name(Emphasis::Dimmed)),
                (&t.label, Some(c.text_muted))
            );
        }
    }

    #[test]
    fn meta_joins_the_parts_it_has_and_truncates() {
        let line = meta(["Mac", "", "Lisbon", "now"]);
        assert_eq!(line.content.as_ref(), "Mac · Lisbon · now");
        assert_eq!(line.role, TextRole::Muted);
        assert_eq!(line.overflow, Overflow::End);
        assert_eq!(meta(Vec::<&str>::new()).content.as_ref(), "");
    }

    #[test]
    fn spoken_text_is_readable_and_heard_as_its_words() {
        let check = caption("✓").spoken("done", "ok");
        assert_eq!(check.readable, Some(ElementId::from("done")));
        assert_eq!(check.spoken.as_deref(), Some("ok"));
        assert_eq!(name("general", Emphasis::Unread).overflow, Overflow::End);
    }
}
