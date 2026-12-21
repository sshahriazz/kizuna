//! Stat tiles and charts (docs/04 §9.8 *Stat tile and chart*; S18's workspace overview).
//!
//! - [`StatTile`]: a number at a glance. A raised block (`bg-raised`, `border-edge`,
//!   `radius-md`) with its label in `small` `text-muted` over its value in `heading`
//!   `text-primary`, tabular. Heard as one group named "Members: 1,284". Still loading
//!   ([`StatTile::loading`]), its value is a skeleton bar in the value's line (once loading
//!   has taken `delay-pending`), so the tile keeps its height and the number lands in place;
//!   heard as "Members: loading", busy.
//! - [`BarChart`]: one series of whole numbers as horizontal bars, longest at the most. Each
//!   bar is `accent-solid` on a baseline in `border-subtle` (the grid), its label in `caption`
//!   `text-secondary` before it and its value in `caption` `text-muted`, tabular, after it. No
//!   animation (§9.8: charts don't move). Screen readers hear it as a table of the same
//!   numbers, named by its label: a row per bar, its label the row header and its value the
//!   cell, so nothing is said only by a bar's length.

mod preview;

use std::sync::Arc;

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, relative,
};

use crate::card::raised;
use crate::press::busy_region;
use crate::theme::Elevation;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A stat tile. Build it with [`stat_tile`].
#[derive(IntoElement)]
pub struct StatTile {
    id: ElementId,
    label: SharedString,
    value: SharedString,
    loading: bool,
}

/// A tile saying `value` ("1,284", or "—" while it isn't known) for `label` ("Members").
#[must_use]
pub fn stat_tile(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> StatTile {
    StatTile {
        id: id.into(),
        label: label.into(),
        value: value.into(),
        loading: false,
    }
}

impl StatTile {
    /// Its value is still on its way: a skeleton bar holds the value's line.
    #[must_use]
    pub const fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }
}

/// What a value still loading is heard as.
const LOADING: &str = "loading";

impl RenderOnce for StatTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let heard = if self.loading {
            LOADING.into()
        } else {
            self.value.clone()
        };
        let name: SharedString = format!("{}: {heard}", self.label).into();
        let selector = self.id.to_string();
        let heading = theme.text.heading.tabular();
        let value = if self.loading {
            let bar = crate::status::skeleton::value_bar(&self.id, &heading, 0.4, window, cx);
            bar.into_any_element()
        } else {
            div()
                .type_style(&heading)
                .text_color(c.text_primary)
                .child(self.value)
                .into_any_element()
        };
        let tile = raised(div(), Elevation::Sheet, &theme)
            .id(self.id)
            .debug_selector(move || selector)
            .role(Role::Group)
            .aria_label(name)
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(s.s1)
            .px(s.s4)
            .py(s.s3)
            .rounded(theme.radius.md)
            .child(
                div()
                    .type_style(&theme.text.small)
                    .text_color(c.text_muted)
                    .child(self.label),
            )
            .child(value);
        if self.loading {
            busy_region(tile)
        } else {
            tile
        }
    }
}

/// One bar: what it counts, how many, and the number as written ("1,284").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartBar {
    pub label: SharedString,
    pub value: u64,
    pub value_text: SharedString,
}

impl ChartBar {
    #[must_use]
    pub fn new(
        label: impl Into<SharedString>,
        value: u64,
        value_text: impl Into<SharedString>,
    ) -> Self {
        Self {
            label: label.into(),
            value,
            value_text: value_text.into(),
        }
    }
}

/// A bar chart. Build it with [`bar_chart`].
#[derive(IntoElement)]
pub struct BarChart {
    id: ElementId,
    label: SharedString,
    columns: (SharedString, SharedString),
    bars: Vec<ChartBar>,
}

/// A chart named `label` ("Members by role") of `bars`, in their order. Screen readers hear a
/// table whose columns are named `columns` ("Role", "Members").
#[must_use]
pub fn bar_chart(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    columns: (&'static str, &'static str),
    bars: Vec<ChartBar>,
) -> BarChart {
    BarChart {
        id: id.into(),
        label: label.into(),
        columns: (columns.0.into(), columns.1.into()),
        bars,
    }
}

/// `id`'s part `name` (a row, a header, a cell).
fn part(id: &ElementId, name: String) -> ElementId {
    ElementId::NamedChild(Arc::new(id.clone()), name.into())
}

/// `value` as a share of `most` (0 when there is nothing to compare with).
#[allow(clippy::cast_precision_loss)]
fn share(value: u64, most: u64) -> f32 {
    if most == 0 {
        0.0
    } else {
        (value as f64 / most as f64).clamp(0.0, 1.0) as f32
    }
}

impl RenderOnce for BarChart {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let most = self.bars.iter().map(|b| b.value).max().unwrap_or(0);
        let caption = theme.text.caption.tabular();
        let id = self.id.clone();
        // The columns' names, heard only (the bars and numbers show them).
        let header = div()
            .id(part(&id, "header".into()))
            .role(Role::Row)
            .aria_row_index(0)
            .h_0()
            .overflow_hidden()
            .child(
                div()
                    .id(part(&id, "column-0".into()))
                    .role(Role::ColumnHeader)
                    .aria_label(self.columns.0.clone()),
            )
            .child(
                div()
                    .id(part(&id, "column-1".into()))
                    .role(Role::ColumnHeader)
                    .aria_label(self.columns.1.clone()),
            );
        let rows = self.bars.into_iter().enumerate().map(|(i, bar)| {
            div()
                .id(part(&id, format!("row-{i}")))
                .role(Role::Row)
                .aria_row_index(i + 1)
                .flex()
                .items_center()
                .gap(s.s3)
                .child(
                    div()
                        .id(part(&id, format!("label-{i}")))
                        .role(Role::RowHeader)
                        .aria_label(bar.label.clone())
                        .flex_none()
                        .w(theme.size.label_column)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .type_style(&caption)
                        .text_color(c.text_secondary)
                        .child(bar.label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(theme.size.progress)
                        .border_l(theme.line.divider)
                        .border_color(c.border_subtle)
                        .child(
                            div()
                                .h_full()
                                .w(relative(share(bar.value, most)))
                                .bg(c.accent_solid),
                        ),
                )
                .child(
                    div()
                        .id(part(&id, format!("value-{i}")))
                        .role(Role::Cell)
                        .aria_label(bar.value_text.clone())
                        .flex_none()
                        .type_style(&caption)
                        .text_color(c.text_muted)
                        .child(bar.value_text),
                )
        });
        let selector = self.id.to_string();
        div()
            .id(self.id)
            .debug_selector(move || selector)
            .role(Role::Table)
            .aria_label(self.label)
            .w_full()
            .flex()
            .flex_col()
            .gap(s.s2)
            .child(header)
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn a_bar_is_its_share_of_the_longest() {
        assert!((share(3, 12) - 0.25).abs() < f32::EPSILON);
        assert!((share(12, 12) - 1.0).abs() < f32::EPSILON);
        assert!(share(0, 0).abs() < f32::EPSILON);
    }
}
