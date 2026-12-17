//! A message row's frame (docs/04 §9.6 "Message row"): the avatar column beside the content
//! column, on the plate the virtual list draws.
//!
//! | Part | Tokens |
//! |---|---|
//! | Padding | `space-message-x` at the sides, `space-message-y` above (the first of a run) and below |
//! | Avatar column | `size-avatar-message` wide, `space-avatar-gap` from the text: the avatar (first of a run), a continuation's time (`micro` at its gutter-time weight, `text-muted`, tabular, right-aligned on the first line, shown on hover), or a system message's icon (`size-icon-md`, `text-muted`, right-aligned) |
//! | Tint | Mentions you: `mention-bg` and a `line-mention` bar in `accent-solid` on the left edge. Yours on its way or queued: `accent-subtle`. Failed: `danger-bg`. Jumped to: `bg-highlight`. All `radius-md`, the plate's corners |
//!
//! The space above a run (`space-message-group`) is outside the plate: the list's
//! [`crate::virtual_list::Row::space_before`]. In a list, a continuation's time is built only
//! while its row is hovered or the keyboard's place ([`crate::virtual_list::drawing`], read as
//! the row is made); drawn on its own it shows on hover. Only a tinted row is rounded and
//! clipped (its fill and the mention bar), so a row at rest sets no content mask.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled as _, Window, div,
};

use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::virtual_list::{RowShown, drawing};
use crate::{ActiveTheme as _, TypographyExt as _};

/// The group the row's hover shows a continuation's time for.
const GROUP: &str = "message-row";

/// What the avatar column holds.
pub enum Lead {
    /// The first of a run: the author's avatar (decorative: the name is beside it).
    Avatar(AnyElement),
    /// A continuation: its time ("09:14"), shown while the row is hovered.
    Time(SharedString),
    /// A system message: its event's icon.
    Icon(Icon),
}

/// The row's fill (§9.6, row variants and states).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RowTint {
    /// No fill: the plate's own (hover, the keyboard's place).
    #[default]
    Rest,
    /// It mentions you: `mention-bg` and the bar.
    Mention,
    /// Yours on its way, queued, or held for review: `accent-subtle`.
    Pending,
    /// Yours, refused or not approved: `danger-bg`.
    Failed,
    /// Jumped to (a reply's original, a pin): `bg-highlight`.
    Highlight,
}

/// A message row's frame. Build it with [`message_row`]; its children are the content column's
/// parts, top to bottom.
#[derive(IntoElement)]
pub struct MessageRow {
    id: ElementId,
    lead: Lead,
    tint: RowTint,
    content: Vec<AnyElement>,
    /// How its list row stands as it was made (`None`: not in a list).
    shown: Option<RowShown>,
}

/// A row with `lead` in its avatar column, with element `id`.
#[must_use]
pub fn message_row(id: impl Into<ElementId>, lead: Lead) -> MessageRow {
    MessageRow {
        id: id.into(),
        lead,
        tint: RowTint::Rest,
        content: Vec::new(),
        shown: drawing(),
    }
}

impl MessageRow {
    #[must_use]
    pub const fn tint(mut self, tint: RowTint) -> Self {
        self.tint = tint;
        self
    }
}

impl ParentElement for MessageRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements);
    }
}

impl RenderOnce for MessageRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (c, s) = (&theme.colors, &theme.space);
        let first = matches!(self.lead, Lead::Avatar(_));
        // A continuation's lead lines up with the first line of its text.
        let line = theme.message_text().line_height;
        let column = div()
            .flex_none()
            .w(theme.size.avatar_message)
            .flex()
            .justify_end();
        let lead = match self.lead {
            Lead::Avatar(avatar) => column.justify_start().child(avatar),
            Lead::Time(time) => {
                let column = column.h(line).items_center();
                let time = || {
                    div()
                        .type_style(&theme.text.micro_gutter_time.tabular())
                        .text_color(c.text_muted)
                        .whitespace_nowrap()
                        .child(time)
                };
                match self.shown {
                    // In a list: built only while shown.
                    Some(shown) => column.when(shown.hot(), |d| d.child(time())),
                    None => column.child(
                        time()
                            .invisible()
                            .group_hover(GROUP, |style| style.visible()),
                    ),
                }
            }
            Lead::Icon(glyph) => column
                .h(line)
                .items_center()
                .child(icon(glyph).icon_size(IconSize::Md).color(IconColor::Muted)),
        };
        let fill = match self.tint {
            RowTint::Rest => None,
            RowTint::Mention => Some(c.mention_bg),
            RowTint::Pending => Some(c.accent_subtle),
            RowTint::Failed => Some(c.danger_bg),
            RowTint::Highlight => Some(c.bg_highlight),
        };
        div()
            .id(self.id)
            .group(GROUP)
            .relative()
            .w_full()
            .flex()
            .gap(s.avatar_gap)
            .px(s.message_x)
            .pb(s.message_y)
            .when(first, |d| d.pt(s.message_y))
            .when_some(fill, |d, fill| {
                d.rounded(theme.radius.md).overflow_hidden().bg(fill)
            })
            .when(self.tint == RowTint::Mention, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(theme.line.mention)
                        .bg(c.accent_solid),
                )
            })
            .child(lead)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .children(self.content),
            )
    }
}
