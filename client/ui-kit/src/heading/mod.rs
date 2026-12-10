//! Headings (docs/04 §9.10 "Headings"): one way to title a page, a section and an onboarding
//! screen, so every screen reads the same to sight and to screen readers. Each is a `Heading`
//! at its level (§11.3: screen titles level 1, sections 2 and 3).
//!
//! | Heading | Type and colour | Level |
//! |---|---|---|
//! | [`page_title`] | `title`, `text-primary`; an intro under it in `small` `text-muted`, `space-1-5` apart | 1 |
//! | [`section_heading`] | `heading`, `text-primary` (a [`Section`] adds its line and group) | 2 |
//! | [`headline`] | `display`, `text-primary`; one or two `body` sentences in `text-secondary` under it | 1 |
//!
//! A title the title face can't draw whole (a channel named in kanji) is drawn whole in the
//! title fallback, never in two faces at once (§3.1); the answer is kept with its string.
//! Headings wrap; they never truncate.

mod preview;
mod section;

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

pub use section::{Section, SectionKind, section};

use crate::{ActiveTheme as _, TypographyExt as _};

/// What a heading titles, which sets its role in the ramp and its level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HeadingKind {
    /// A page or a dialog: `title`, level 1.
    #[default]
    Page,
    /// A section of a page, a panel or a dialog: `heading`, level 2.
    Section,
    /// An onboarding or empty-state headline: `display`, level 1.
    Headline,
}

impl HeadingKind {
    /// Its level when the outline doesn't say otherwise.
    #[must_use]
    pub const fn level(self) -> usize {
        match self {
            Self::Page | Self::Headline => 1,
            Self::Section => 2,
        }
    }
}

/// A heading. Build it with [`page_title`], [`section_heading`] or [`headline`].
#[derive(IntoElement)]
pub struct Heading {
    id: ElementId,
    text: SharedString,
    kind: HeadingKind,
    level: Option<usize>,
    intro: Option<SharedString>,
}

fn heading(id: impl Into<ElementId>, text: impl Into<SharedString>, kind: HeadingKind) -> Heading {
    Heading {
        id: id.into(),
        text: text.into(),
        kind,
        level: None,
        intro: None,
    }
}

/// A page's (or a dialog's) title, with element `id`.
#[must_use]
pub fn page_title(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Heading {
    heading(id, text, HeadingKind::Page)
}

/// A section's heading alone, with element `id`; [`section`] wraps one round its content.
#[must_use]
pub fn section_heading(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Heading {
    heading(id, text, HeadingKind::Section)
}

/// An onboarding or empty-state headline, with element `id`.
#[must_use]
pub fn headline(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Heading {
    heading(id, text, HeadingKind::Headline)
}

impl Heading {
    /// Its level, where the page's outline decides it (a person's name at level 2 in a
    /// profile). Levels start at 1.
    #[must_use]
    pub fn level(mut self, level: usize) -> Self {
        self.level = Some(level.max(1));
        self
    }

    /// One or two sentences under it: under a page title in `small` `text-muted`, under a
    /// headline in `body` `text-secondary`; a section's line is [`Section::about`]'s. Read on
    /// its own after the heading.
    #[must_use]
    pub fn intro(mut self, intro: impl Into<SharedString>) -> Self {
        let intro = intro.into();
        self.intro = (!intro.is_empty()).then_some(intro);
        self
    }
}

impl RenderOnce for Heading {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (t, c, s) = (&theme.text, &theme.colors, &theme.space);
        let (role, intro_role, intro_colour, gap) = match self.kind {
            HeadingKind::Page => (&t.title, &t.small, c.text_muted, s.s1_5),
            HeadingKind::Section => (&t.heading, &t.small, c.text_secondary, s.s1_5),
            HeadingKind::Headline => (&t.display, &t.body, c.text_secondary, s.s3),
        };
        let style = role.for_title(&self.text, &theme.title_fallback);
        let title = div()
            .id("heading")
            .role(Role::Heading)
            .aria_level(self.level.unwrap_or(self.kind.level()))
            .aria_label(self.text.clone())
            .type_style(&style)
            .text_color(c.text_primary)
            .child(self.text);
        let intro = self.intro.map(|intro| {
            div()
                .id("intro")
                .role(Role::Label)
                .aria_label(intro.clone())
                .type_style(intro_role)
                .text_color(intro_colour)
                .child(intro)
        });
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .min_w_0()
            .gap(gap)
            .child(title)
            .children(intro)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_take_their_outline_levels_unless_told() {
        assert_eq!(HeadingKind::Page.level(), 1);
        assert_eq!(HeadingKind::Headline.level(), 1);
        assert_eq!(HeadingKind::Section.level(), 2);
        let h = section_heading("s", "Notifications").level(3);
        assert_eq!(h.level, Some(3));
        assert_eq!(page_title("p", "Settings").level(0).level, Some(1));
        assert_eq!(page_title("p", "Settings").intro("").intro, None);
    }
}
