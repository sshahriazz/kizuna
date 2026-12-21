//! Surfaces that only hold others (docs/04 §9.8 "Card, panel and well"): the **panel**, a
//! raised block of setting rows, a table or a profile section, and the **well**, a recessed
//! block for details under an expandable row, logs and read-only text. Neither is pressed: a
//! block you open or act on is a [`Card`](super::Card).
//!
//! [`raised`] is the kit's surface builder (§9.0): a level's fill, edge and shadow, with the
//! high-contrast edge and no soft shadow there, read from the theme, so no component repeats
//! the high-contrast rule.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled, Window, div,
};

use crate::theme::Elevation;
use crate::{ActiveTheme as _, Theme};

/// A raised surface at `level` (a sheet or lifted): `bg-raised`, the level's edge at
/// `line-edge` (`border-edge`, or `border-strong` in high contrast) and its shadow. The caller
/// gives the radius.
pub(crate) fn raised<E: Styled>(el: E, level: Elevation, theme: &Theme) -> E {
    let c = &theme.colors;
    el.bg(c.bg_raised)
        .border(theme.line.edge)
        .border_color(theme.edge(level).unwrap_or(c.border_edge))
        .shadow(theme.elevation(level).to_vec())
}

/// Which surface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SurfaceKind {
    /// Raised (level 1): `bg-raised`, `border-edge`, `radius-md`, `shadow-1`, padded
    /// `space-3` × `space-4`.
    #[default]
    Panel,
    /// Recessed (level 0): `bg-sunken`, `border-subtle`, `radius-md`, no shadow, padded
    /// `space-3`, its parts `space-2` apart.
    Well,
}

/// A panel or a well. Build it with [`panel`] or [`well`]; its children are what it holds.
#[derive(IntoElement)]
pub struct Surface {
    kind: SurfaceKind,
    name: Option<(ElementId, SharedString)>,
    /// A panel of rows that pad themselves (setting rows), split by rules.
    rows: bool,
    /// It takes the height left in its column (a list that scrolls inside it).
    fill: bool,
    children: Vec<AnyElement>,
}

/// A raised block that only holds others: setting rows, a table, a profile section.
#[must_use]
pub fn panel() -> Surface {
    Surface {
        kind: SurfaceKind::Panel,
        name: None,
        rows: false,
        fill: false,
        children: Vec::new(),
    }
}

/// A recessed block: details under an expandable row, logs, read-only text.
#[must_use]
pub fn well() -> Surface {
    Surface {
        kind: SurfaceKind::Well,
        ..panel()
    }
}

impl Surface {
    /// Makes it a group screen readers hear as `label` (a profile section, "Logs"), with
    /// element `id`. Without a name it is only a look, and its contents stand on their own.
    #[must_use]
    pub fn named(mut self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        self.name = Some((id.into(), label.into()));
        self
    }
}

impl Surface {
    /// A panel of setting rows (docs/04 §9.4): the rows pad themselves (`space-3` × `space-4`,
    /// as a panel would), so the panel adds none, and `line-divider` rules in `border-subtle`
    /// split them across its whole width.
    #[must_use]
    pub const fn rows(mut self) -> Self {
        self.rows = true;
        self
    }

    /// Takes the height left in the column it is in (`flex_1`), for a list that scrolls inside
    /// it while what is above it stays (a page made with `PageBody::fill`).
    #[must_use]
    pub const fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
}

impl ParentElement for Surface {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Surface {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (c, s) = (&theme.colors, &theme.space);
        let el = div()
            .flex()
            .flex_col()
            .min_w_0()
            .rounded(theme.radius.md)
            .text_color(c.text_primary);
        let el = match self.kind {
            SurfaceKind::Panel if self.rows => raised(el, Elevation::Sheet, theme),
            SurfaceKind::Panel => raised(el, Elevation::Sheet, theme).py(s.s3).px(s.s4),
            SurfaceKind::Well => el
                .gap(s.s2)
                .p(s.s3)
                .bg(c.bg_sunken)
                .border(theme.line.divider)
                .border_color(c.border_subtle),
        }
        .when(self.fill, |el| el.flex_1().min_h_0())
        .children(split(self.children, self.rows));
        match self.name {
            Some((id, label)) => el
                .id(id)
                .role(Role::Group)
                .aria_label(label)
                .into_any_element(),
            None => el.into_any_element(),
        }
    }
}

/// `children`, with a rule between each two when `rows`.
fn split(children: Vec<AnyElement>, rows: bool) -> Vec<AnyElement> {
    if !rows {
        return children;
    }
    let mut out = Vec::with_capacity(children.len() * 2);
    for (i, child) in children.into_iter().enumerate() {
        if i > 0 {
            out.push(crate::layout::divider().into_any_element());
        }
        out.push(child);
    }
    out
}
