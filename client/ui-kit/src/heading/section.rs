//! Sections (docs/04 §9.10 "Headings"): a titled part of a page, a panel or a dialog, which a
//! screen reader hears as a group named by its title.
//!
//! - A **heading** section: a `heading` (level 2) and an optional line in `small`
//!   `text-secondary`, then its content `space-4` below, its parts `space-6` apart (form
//!   sections, §5).
//! - A **label** section: a group label over list rows (results, members, a sidebar's groups):
//!   `caption` at its category weight in `text-muted` on a `size-row-section` row (§9.4: a
//!   section header's row with no chevron and no button; the collapsible header is
//!   `list_item::SectionHeader`), inset like the rows' text when it
//!   sits over rows, and no heading: the label names its group. Its rows follow directly.
//! - A **place** section: a group of results under where they are (the search overlay's
//!   heading rows, §9.9): the place's glyph at `size-icon-sm` in `text-muted`, its name in
//!   `label`, and a note after it (the day) in `caption` `text-muted`, `space-1-5` apart on a
//!   `size-row-section` row. Its group is named by [`Section::accessible_name`] when the
//!   glyph says something ("#design, Today"), else by its title and note.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::section_heading;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::text::{Emphasis, caption, name};
use crate::{ActiveTheme as _, TypographyExt as _};

/// How a section is titled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SectionKind {
    /// A heading over its content.
    #[default]
    Heading,
    /// A quiet group label over list rows; not a heading.
    Label,
    /// Where the rows under it are: a glyph, the place's name, a note ([`Section::glyph`],
    /// [`Section::about`]); not a heading.
    Place,
}

/// A titled group. Build it with [`section`]; its children are its content.
#[derive(IntoElement)]
pub struct Section {
    id: ElementId,
    title: SharedString,
    kind: SectionKind,
    level: usize,
    about: Option<SharedString>,
    row_inset: bool,
    glyph: Option<Icon>,
    name: Option<SharedString>,
    children: Vec<AnyElement>,
}

/// A section titled `title`, with element `id`: a group named `title`.
#[must_use]
pub fn section(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Section {
    Section {
        id: id.into(),
        title: title.into(),
        kind: SectionKind::Heading,
        level: 2,
        about: None,
        row_inset: false,
        glyph: None,
        name: None,
        children: Vec::new(),
    }
}

impl Section {
    /// A heading section (the default) or a group label over rows.
    #[must_use]
    pub const fn kind(mut self, kind: SectionKind) -> Self {
        self.kind = kind;
        self
    }

    /// The heading's level (2 by default; 3 inside a section).
    #[must_use]
    pub fn level(mut self, level: usize) -> Self {
        self.level = level.max(1);
        self
    }

    /// A place section's glyph, before its name.
    #[must_use]
    pub const fn glyph(mut self, glyph: Icon) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// What its group is called, when the title alone doesn't say it (a place section whose
    /// glyph tells a channel from a person: "#design, Today").
    #[must_use]
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// A line under a heading section's title, in `small` `text-secondary`; a place section's
    /// note after its name.
    #[must_use]
    pub fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }

    /// Insets a group label by `space-row-x`, so it lines up with the text of the rows under
    /// it.
    #[must_use]
    pub const fn over_rows(mut self) -> Self {
        self.row_inset = true;
        self
    }
}

impl ParentElement for Section {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Section {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (c, s) = (&theme.colors, &theme.space);
        let named = self.name.clone().unwrap_or_else(|| match &self.about {
            Some(about) if self.kind == SectionKind::Place => {
                format!("{}, {about}", self.title).into()
            }
            _ => self.title.clone(),
        });
        let group = div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(named)
            .flex()
            .flex_col()
            .min_w_0();
        match self.kind {
            SectionKind::Heading => {
                let mut title = section_heading("title", self.title).level(self.level);
                if let Some(about) = self.about {
                    title = title.intro(about);
                }
                group.gap(s.s4).child(title).child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .gap(s.s6)
                        .children(self.children),
                )
            }
            SectionKind::Label => group
                .child(
                    div()
                        .flex()
                        .items_center()
                        .min_h(theme.size.row_section)
                        .min_w_0()
                        .when(self.row_inset, |el| el.px(s.row_x))
                        // The section header's row without its chevron (§9.4 "Section header":
                        // a group label is the same row), so the same category weight.
                        .type_style(&theme.text.caption_category)
                        .text_color(c.text_muted)
                        .child(div().min_w_0().truncate().child(self.title)),
                )
                .children(self.children),
            SectionKind::Place => group
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s.s1_5)
                        .min_h(theme.size.row_section)
                        .min_w_0()
                        .when(self.row_inset, |el| el.px(s.row_x))
                        .children(
                            self.glyph
                                .map(|g| icon(g).icon_size(IconSize::Sm).color(IconColor::Muted)),
                        )
                        .child(name(self.title, Emphasis::Normal).truncate())
                        .children(self.about.map(caption)),
                )
                .children(self.children),
        }
    }
}
