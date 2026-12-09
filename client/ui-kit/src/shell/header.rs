//! The pane header (docs/04 §9.5 "Pane header"): a bar `layout-header` tall (compact
//! density's in a short window, §5.1), padded `space-4-5` on the leading side and `space-3` on
//! the trailing one, with a `line-divider` rule in `border-subtle` under it. In it, `space-2`
//! apart: what goes before the title (a back button, the pane's icon), the title (`title` when
//! it names a place, `heading` when it names a pane; it truncates), a count in `small`
//! `text-muted` heard with the title ("Members, 14"), a subtitle in `small` `text-muted` after
//! a `line-divider` divider with `space-2-5` before it (a channel's topic: it truncates
//! first), and the actions at the end, `space-0-5` apart.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::registry::{self, Component, Scope};
use crate::responsive::WindowClass;
use crate::{ActiveTheme as _, TypographyExt as _};

/// What the title names, which sets its type role.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TitleKind {
    /// A place (a channel, a workspace, a settings page): `title`.
    #[default]
    Place,
    /// A pane ("Thread", "Members", "Pinned messages", "Files", "Details"): `heading`.
    Pane,
}

/// A pane's heading row. Build it with [`pane_header`]; its children are the actions.
#[derive(IntoElement)]
pub struct PaneHeader {
    id: ElementId,
    title: SharedString,
    kind: TitleKind,
    level: usize,
    count: Option<usize>,
    subtitle: Option<(ElementId, SharedString)>,
    leading: Vec<AnyElement>,
    actions: Vec<AnyElement>,
}

/// A pane's heading row with `title`, a heading at `level` for screen readers (whose element
/// is `id`).
#[must_use]
pub fn pane_header(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    level: usize,
) -> PaneHeader {
    PaneHeader {
        id: id.into(),
        title: title.into(),
        kind: TitleKind::Place,
        level,
        count: None,
        subtitle: None,
        leading: Vec::new(),
        actions: Vec::new(),
    }
}

impl PaneHeader {
    /// What the title names (a place by default).
    #[must_use]
    pub const fn kind(mut self, kind: TitleKind) -> Self {
        self.kind = kind;
        self
    }

    /// How many things the pane lists, shown after the title and heard with it.
    #[must_use]
    pub const fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// A line after the title (a channel's topic, "#design" for a thread): muted, after a
    /// divider, truncating first; a screen reader label with `id`. An empty one shows nothing.
    #[must_use]
    pub fn subtitle(mut self, id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.subtitle = (!text.is_empty()).then(|| (id.into(), text));
        self
    }

    /// Something before the title: the back button, or the pane's icon.
    #[must_use]
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading.push(element.into_any_element());
        self
    }
}

impl ParentElement for PaneHeader {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.actions.extend(elements);
    }
}

/// `n` with thousands grouped ("1,284").
fn grouped(n: usize) -> String {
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

impl RenderOnce for PaneHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let class = WindowClass::of(window, cx);
        let title_style = match self.kind {
            TitleKind::Place => &theme.text.title,
            TitleKind::Pane => &theme.text.heading,
        };
        let count = self.count.map(grouped);
        let spoken: SharedString = match &count {
            Some(n) => format!("{}, {n}", self.title).into(),
            None => self.title.clone(),
        };
        let heading = div()
            .id(self.id)
            .role(Role::Heading)
            .aria_level(self.level)
            .aria_label(spoken)
            .min_w_0()
            .flex()
            .items_baseline()
            .gap(s.s2)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .type_style(title_style)
                    .text_color(c.text_primary)
                    .child(self.title),
            )
            .children(count.map(|n| {
                div()
                    .flex_none()
                    .type_style(&theme.text.small)
                    .text_color(c.text_muted)
                    .child(n)
            }));
        // The topic takes only the room left over (a zero basis), so it truncates first.
        let subtitle = self.subtitle.map(|(id, text)| {
            div()
                .id(id)
                .role(Role::Label)
                .aria_label(text.clone())
                .flex_1()
                .min_w_0()
                .truncate()
                .ml(s.s0_5)
                .pl(s.s2_5)
                .border_l(theme.line.divider)
                .border_color(c.border_subtle)
                .type_style(&theme.text.small)
                .text_color(c.text_muted)
                .child(text)
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(s.s2)
            .h(theme.pane_header(class))
            .pl(s.s4_5)
            .pr(s.s3)
            .border_b(theme.line.divider)
            .border_color(c.border_subtle)
            .children(self.leading)
            .child(heading)
            .children(subtitle)
            .child(
                div()
                    .ml_auto()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(s.s0_5)
                    .children(self.actions),
            )
    }
}

impl Component for PaneHeader {
    const NAME: &'static str = "Pane header";
    const SCOPE: Scope = Scope::Shell;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "A pane's heading row: a place's title or a pane's name, \
        its count heard with it, a topic that truncates first, and the pane's actions.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let topic = "Everything about the design language, the identities and the kit; \
            long enough to truncate.";
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s4)
            .bg(theme.colors.bg_app)
            .child(
                pane_header("preview-header-place", "design", 1).subtitle("preview-topic", topic),
            )
            .child(
                pane_header("preview-header-pane", "Members", 2)
                    .kind(TitleKind::Pane)
                    .count(1284),
            )
            .child(pane_header("preview-header-plain", "Settings", 1))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::grouped;

    #[test]
    fn counts_group_their_thousands() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1284), "1,284");
        assert_eq!(grouped(1_000_000), "1,000,000");
    }
}
