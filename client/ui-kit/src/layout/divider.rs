//! Dividers (docs/04 §9.8 "Divider", §4 *Lines*): a `line-divider` rule in `border-subtle`
//! across its container, or down it. A **labelled** divider ("Today", "New messages") draws
//! its rules at `line-edge` and its label in `caption` at the day-divider weight, `text-muted`,
//! where the identity's `day-divider` variant puts it: centred on a `corner-pill` chip
//! (`bg-raised`, `border-edge` or high contrast's `border-strong`, `space-3` at its sides)
//! between two rules `space-3` away, or at the start with no chip and one rule `space-2` after
//! it. A strong divider ("New
//! messages") has its label in `text-primary` and its rules in `border-strong`: unread is ink,
//! not the accent.
//!
//! A plain rule is decoration and isn't in the accessibility tree; a label is read on its own.

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::theme::Elevation;
use crate::tokens::DayDivider;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A rule, with or without a label. Build it with [`divider`].
#[derive(IntoElement)]
pub struct Divider {
    vertical: bool,
    strong: bool,
    label: Option<(ElementId, SharedString)>,
}

/// A rule across its container.
#[must_use]
pub const fn divider() -> Divider {
    Divider {
        vertical: false,
        strong: false,
        label: None,
    }
}

impl Divider {
    /// A rule down its container instead (between groups in a toolbar), as tall as it.
    #[must_use]
    pub const fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// A label on the rule, read on its own, with element `id`.
    #[must_use]
    pub fn label(mut self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        self.label = Some((id.into(), label.into()));
        self
    }

    /// The label in `text-primary` and the rules in `border-strong` ("New messages").
    #[must_use]
    pub const fn strong(mut self) -> Self {
        self.strong = true;
        self
    }
}

impl RenderOnce for Divider {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let c = &theme.colors;
        let (ink, rule) = if self.strong {
            (c.text_primary, c.border_strong)
        } else {
            (c.text_muted, c.border_subtle)
        };
        let Some((id, label)) = self.label else {
            let line = div().flex_none().bg(rule);
            let line = if self.vertical {
                line.h_full().w(theme.line.divider)
            } else {
                line.w_full().h(theme.line.divider)
            };
            return line.into_any_element();
        };
        let style = &theme.text.caption_day_divider;
        let rule_el = || div().flex_1().h(theme.line.edge).bg(rule);
        let text = div()
            .id(id)
            .role(Role::Label)
            .aria_label(label.clone())
            .flex_none()
            .type_style(style)
            .text_color(ink)
            .child(label);
        let row = div().flex().items_center().w_full().min_w_0();
        match theme.variants.day_divider {
            DayDivider::Chip => {
                let height = style.line_height + theme.line.edge * 2.;
                let chip = text
                    .px(theme.space.s3)
                    .rounded(theme.corner.pill.radius(height))
                    .bg(c.bg_raised)
                    .border(theme.line.edge)
                    .border_color(theme.edge(Elevation::Sheet).unwrap_or(c.border_edge));
                row.gap(theme.space.s3)
                    .child(rule_el())
                    .child(chip)
                    .child(rule_el())
                    .into_any_element()
            }
            DayDivider::Plain => row
                .gap(theme.space.s2)
                .child(text)
                .child(rule_el())
                .into_any_element(),
        }
    }
}
