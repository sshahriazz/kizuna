//! Unread marks (docs/04 §9.7 "Count badge and unread marks", §9.5 "Workspace rail"):
//!
//! - **Unread dot** ([`unread_dot`]): `size-dot`, round, `unread-dot`: a badge without a count.
//! - **Count badge** ([`count_badge`]): `size-badge` tall and at least as wide, `space-1-5` at
//!   the sides, `corner-badge`, `micro` (tabular) in `badge-text` on `badge-bg`; "99+" above
//!   99. One badge tone for mentions, DMs and anything waiting on you (§2.3). With a
//!   [`CountMotion`] it fades in when it appears and cross-fades its number (§7.3 rows 48–49).
//! - **Rail pills** ([`rail_pill`]): a `line-rail-pill` bar on the rail's left edge, its right
//!   corners rounded: the active pill (`accent-solid`, 62 % of the tile tall) and the unread
//!   pill (`unread-dot`, `rail-unread-pill-height` tall). The rail places it beside its tile.
//!
//! Inside a row these are decoration: the row's name says "unread" and the exact count
//! (`list_item::accessible_name`). On their own they are images named by what they say
//! (`label`), so colour is never the only signal (§11.1). None of them moves on its own: a dot
//! or pill appears and goes at once (row 47).

use std::sync::LazyLock;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::count::{CountFrame, CountMotion, CountRule};
use crate::{ActiveTheme as _, TypographyExt as _};

/// The numbers a badge shows, "0" … "99", made once, so drawing one allocates nothing.
fn digits(n: u32) -> Option<&'static str> {
    static DIGITS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
        (0..100_u32)
            .map(|n| -> &'static str { Box::leak(n.to_string().into_boxed_str()) })
            .collect()
    });
    usize::try_from(n).ok().and_then(|n| DIGITS.get(n).copied())
}

/// What a count badge shows for `count`: the number, or "99+" above 99 (§3.3), so a badge never
/// grows past three characters. Screen readers hear the exact count from the row's name.
#[must_use]
pub fn count_text(count: u32) -> SharedString {
    digits(count).map_or(SharedString::new_static("99+"), SharedString::new_static)
}

/// `count` in full, as a plain count or the jump pill shows it ("1234 new messages").
#[must_use]
pub fn plain_count(count: u32) -> SharedString {
    digits(count).map_or_else(|| count.to_string().into(), SharedString::new_static)
}

/// The unread dot. Build it with [`unread_dot`].
#[derive(IntoElement)]
pub struct UnreadDot {
    label: Option<(ElementId, SharedString)>,
}

/// An unread dot, decorative (the row it sits in says "unread").
#[must_use]
pub const fn unread_dot() -> UnreadDot {
    UnreadDot { label: None }
}

impl UnreadDot {
    /// On its own: an image named `label` ("Unread").
    #[must_use]
    pub fn label(mut self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        self.label = Some((id.into(), label.into()));
        self
    }
}

impl RenderOnce for UnreadDot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let dot = div()
            .flex_none()
            .size(theme.size.dot)
            .rounded_full()
            .bg(theme.colors.unread_dot);
        named(dot, self.label)
    }
}

/// A count badge. Build it with [`count_badge`].
#[derive(IntoElement)]
pub struct CountBadge {
    count: u32,
    motion: Option<CountMotion>,
    frame: Option<CountFrame>,
    label: Option<(ElementId, SharedString)>,
}

/// A count badge showing `count` (nothing at 0), decorative (its row says the count).
#[must_use]
pub const fn count_badge(count: u32) -> CountBadge {
    CountBadge {
        count,
        motion: None,
        frame: None,
        label: None,
    }
}

impl CountBadge {
    /// Appears and counts with `motion` (§7.3 rows 48–49), the caller's, kept with the row.
    #[must_use]
    pub fn motion(mut self, motion: &CountMotion) -> Self {
        self.motion = Some(motion.clone());
        self
    }

    /// Draws `frame`, sampled by a parent that fades with it (the rail tile's ring), in place
    /// of sampling a motion itself.
    #[must_use]
    pub(crate) const fn frame(mut self, frame: CountFrame) -> Self {
        self.frame = Some(frame);
        self
    }

    /// On its own (over a rail tile): an image named `label` ("3 mentions"), with the exact
    /// count.
    #[must_use]
    pub fn label(mut self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        self.label = Some((id.into(), label.into()));
        self
    }
}

impl RenderOnce for CountBadge {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let frame = match (self.frame, &self.motion) {
            (Some(frame), _) => frame,
            (None, Some(motion)) => motion.sample(self.count, CountRule::Badge, window, cx),
            (None, None) => CountFrame::still(self.count),
        };
        if frame.shown <= 0.0 {
            return div().into_any_element();
        }
        let theme = cx.theme();
        let side = theme.size.badge;
        let number = |count: u32, opacity: f32| {
            div()
                .when(opacity < 1.0, |d| d.opacity(opacity))
                .child(count_text(count))
        };
        let badge = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(side)
            .min_w(side)
            .px(theme.space.s1_5)
            .rounded(theme.corner.badge.radius(side))
            .bg(theme.colors.badge_bg)
            .text_color(theme.colors.badge_text)
            .type_style(&theme.text.micro)
            .whitespace_nowrap()
            .when(frame.shown < 1.0, |d| d.opacity(frame.shown))
            .child(number(frame.count, frame.opacity))
            // The number before fades out in the same place (row 49).
            .when_some(frame.leaving, |d, (before, opacity)| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(number(before, opacity)),
                )
            });
        named(badge, self.label)
    }
}

/// Which rail pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RailPillKind {
    /// The selected workspace: `accent-solid`, 62 % of the tile tall.
    Active,
    /// A workspace with something unread: `unread-dot`, `rail-unread-pill-height` tall.
    Unread,
}

/// A rail pill. Build it with [`rail_pill`].
#[derive(IntoElement)]
pub struct RailPill {
    kind: RailPillKind,
    label: Option<(ElementId, SharedString)>,
}

/// The rail's `kind` pill, decorative (the tile says whether it is selected or unread). Place it
/// on the rail's left edge, centred on its tile.
#[must_use]
pub const fn rail_pill(kind: RailPillKind) -> RailPill {
    RailPill { kind, label: None }
}

impl RailPill {
    /// On its own: an image named `label` ("Unread").
    #[must_use]
    pub fn label(mut self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        self.label = Some((id.into(), label.into()));
        self
    }
}

impl RenderOnce for RailPill {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (height, fill) = match self.kind {
            RailPillKind::Active => (
                theme.size.rail_tile * theme.layout.rail_active_pill_height_fraction,
                theme.colors.accent_solid,
            ),
            RailPillKind::Unread => (
                theme.layout.rail_unread_pill_height,
                theme.colors.unread_dot,
            ),
        };
        let pill = div()
            .flex_none()
            .w(theme.line.rail_pill)
            .h(height)
            .rounded_r(theme.radius.full)
            .bg(fill);
        named(pill, self.label)
    }
}

/// `mark` as decoration, or as an image named `label`.
fn named(mark: gpui::Div, label: Option<(ElementId, SharedString)>) -> AnyElement {
    match label {
        Some((id, label)) => mark
            .id(id)
            .role(Role::Image)
            .aria_label(label)
            .into_any_element(),
        None => mark.into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_stop_at_99_and_plain_counts_never_do() {
        let shown = |count: u32| count_text(count).to_string();
        assert_eq!(shown(0), "0");
        assert_eq!(shown(7), "7");
        assert_eq!(shown(99), "99");
        assert_eq!(shown(100), "99+");
        assert_eq!(shown(u32::MAX), "99+");
        assert_eq!(plain_count(42).to_string(), "42");
        assert_eq!(plain_count(1_234).to_string(), "1234");
    }

    #[test]
    fn the_numbers_are_made_once() {
        let a = digits(42).map(str::as_ptr);
        let b = digits(42).map(str::as_ptr);
        assert!(a.is_some() && a == b, "the same static string each time");
    }
}
