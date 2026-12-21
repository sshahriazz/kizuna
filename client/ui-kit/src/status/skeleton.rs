//! Skeletons (docs/04 §9.8 *Skeleton*): blocks shaped like what is loading, shown only once
//! loading has taken longer than `delay-pending`, so a fast load goes straight to its content.
//! A message is an avatar block at `size-avatar-message` with a name bar and two text bars at
//! 60–90 % of the line; a row is an icon block and one bar; a line of text is one bar. A bar is
//! as tall as its role's font size, centred in the role's line height, so the content that
//! replaces it lands where it stood. The blocks pulse together (§7.3 row 62) and hold still
//! under reduce motion.
//!
//! Screen readers hear one group named for what is loading ("Loading messages"), marked busy;
//! the blocks themselves are decorative and not in the tree.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, relative,
};

use super::skeleton_block::{Corners, block};
use super::{child_id, pending};
use crate::press::busy_region;
use crate::typography::TypeStyle;
use crate::{ActiveTheme as _, Theme};

/// What a skeleton stands for, and how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkeletonShape {
    /// Messages in a channel: an avatar, a name and two lines each.
    Messages(usize),
    /// Rows of a list or the sidebar: an icon and a label each.
    Rows(usize),
    /// Lines of text.
    Lines(usize),
    /// A bar chart's bars (`chart::bar_chart`): a label, a bar and a number each, at the
    /// chart's own row height and gap, so the chart lands where its skeleton stood.
    Chart(usize),
}

/// The bars' widths, as shares of their line, taken in turn (60–90 %).
const WIDTHS: [f32; 5] = [0.9, 0.7, 0.8, 0.6, 0.75];

/// A name bar's width, as a share of its line.
const NAME: f32 = 0.3;

/// A skeleton. Build it with [`skeleton`].
#[derive(IntoElement)]
pub struct Skeleton {
    id: ElementId,
    label: SharedString,
    shape: SkeletonShape,
    at_once: bool,
}

/// A skeleton of `shape` named `label` ("Loading messages"), with element `id`.
#[must_use]
pub fn skeleton(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    shape: SkeletonShape,
) -> Skeleton {
    Skeleton {
        id: id.into(),
        label: label.into(),
        shape,
        at_once: false,
    }
}

impl Skeleton {
    /// Shows it at once, without waiting for `delay-pending`: for a caller that has already
    /// waited, and the Gallery.
    #[must_use]
    pub const fn at_once(mut self, at_once: bool) -> Self {
        self.at_once = at_once;
        self
    }
}

impl RenderOnce for Skeleton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let due = self.at_once || pending::due(&self.id, window, cx);
        let selector = self.id.to_string();
        let holder = div()
            .id(self.id.clone())
            .debug_selector(move || selector)
            .w_full();
        if !due {
            return holder;
        }
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let mut key = Keys::new(&self.id);
        let (gap, items): (_, Vec<Div>) = match self.shape {
            SkeletonShape::Messages(n) => (
                s.message_group,
                (0..n)
                    .map(|i| message(i, &mut key, &theme, window, cx))
                    .collect(),
            ),
            SkeletonShape::Rows(n) => (
                gpui::Pixels::ZERO,
                (0..n)
                    .map(|i| row(i, &mut key, &theme, window, cx))
                    .collect(),
            ),
            SkeletonShape::Lines(n) => (
                gpui::Pixels::ZERO,
                (0..n)
                    .map(|i| {
                        bar(
                            key.next(),
                            &theme.text.body,
                            WIDTHS[i % WIDTHS.len()],
                            window,
                            cx,
                        )
                    })
                    .collect(),
            ),
            SkeletonShape::Chart(n) => (
                s.s2,
                (0..n)
                    .map(|i| chart_row(i, &mut key, &theme, window, cx))
                    .collect(),
            ),
        };
        // A chart's heard-only header row takes a gap above its first bar.
        let header_gap = matches!(self.shape, SkeletonShape::Chart(_));
        let group = holder
            .when(header_gap, |d| d.pt(gap))
            .role(Role::Group)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(gap)
            .children(items);
        busy_region(group)
    }
}

/// Each block's keyed-state id, in drawing order, unique within the skeleton.
struct Keys {
    base: ElementId,
    next: usize,
}

impl Keys {
    fn new(id: &ElementId) -> Self {
        Self {
            base: child_id(id, "block"),
            next: 0,
        }
    }

    fn next(&mut self) -> ElementId {
        self.next += 1;
        ElementId::NamedChild(
            Arc::new(self.base.clone()),
            SharedString::from(self.next.to_string()),
        )
    }
}

/// A bar for text in `role`, `share` of its line wide: as tall as the role's font size, centred
/// in its line height.
fn bar(id: ElementId, role: &TypeStyle, share: f32, window: &mut Window, cx: &mut App) -> Div {
    div()
        .w_full()
        .h(role.line_height)
        .flex()
        .items_center()
        .child(
            block(id, Corners::Bar, window, cx)
                .w(relative(share))
                .h(role.size),
        )
}

/// A value still loading in `role` (a stat tile's number), keyed `id`: a line of `role`'s
/// height, its bar `share` wide once loading has taken `delay-pending`, so the value that
/// replaces it lands where it stood.
pub(crate) fn value_bar(
    id: &ElementId,
    role: &TypeStyle,
    share: f32,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    if pending::due(id, window, cx) {
        bar(child_id(id, "bar"), role, share, window, cx)
    } else {
        div().w_full().h(role.line_height)
    }
}

/// The `i`th bar of a chart: its label, its bar and its number, a caption line tall (the
/// chart's row: `chart::bar_chart`).
fn chart_row(i: usize, key: &mut Keys, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let caption = &theme.text.caption;
    div()
        .flex()
        .items_center()
        .gap(theme.space.s3)
        .child(div().flex_none().w(theme.size.label_column).child(bar(
            key.next(),
            caption,
            NAME * 2.,
            window,
            cx,
        )))
        .child(
            div().flex_1().min_w_0().child(
                block(key.next(), Corners::Bar, window, cx)
                    .w(relative(WIDTHS[i % WIDTHS.len()]))
                    .h(theme.size.progress),
            ),
        )
        .child(div().flex_none().w(theme.size.icon_lg).child(bar(
            key.next(),
            caption,
            1.,
            window,
            cx,
        )))
}

/// The `i`th message: an avatar block, a name bar and two text bars.
fn message(i: usize, key: &mut Keys, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let (s, t) = (&theme.space, &theme.text);
    let avatar = theme.size.avatar_message;
    let lines = [WIDTHS[i % WIDTHS.len()], WIDTHS[(i + 2) % WIDTHS.len()]];
    div()
        .flex()
        .items_start()
        .gap(s.avatar_gap)
        .px(s.message_x)
        .py(s.message_y)
        .child(
            block(key.next(), Corners::Avatar, window, cx)
                .flex_none()
                .size(avatar),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(bar(key.next(), &t.body_strong, NAME, window, cx))
                .children(lines.map(|share| bar(key.next(), &t.body, share, window, cx))),
        )
}

/// The `i`th row: an icon block and a label bar, `size-row-nav` tall.
fn row(i: usize, key: &mut Keys, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let s = &theme.space;
    div()
        .h(theme.size.row_nav)
        .flex()
        .items_center()
        .gap(s.row_icon)
        .px(s.row_x)
        .child(
            block(key.next(), Corners::Bar, window, cx)
                .flex_none()
                .size(theme.size.icon_md),
        )
        .child(div().flex_1().min_w_0().child(bar(
            key.next(),
            &theme.text.body,
            WIDTHS[i % WIDTHS.len()],
            window,
            cx,
        )))
}
