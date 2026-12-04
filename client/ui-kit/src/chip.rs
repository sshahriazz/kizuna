//! Chips (§9 Chips): small, rounded, clickable labels.
//!
//! - [`chip`]: a **filter** that turns on and off (`aria-pressed`);
//! - [`removable_chip`]: a chosen thing (a recipient) that a click removes;
//! - [`reaction`]: an emoji with its count; yours is accent-outlined, and
//!   the emoji hops when the count changes;
//! - [`icon_chip`]: an icon-only chip beside the others ("add a reaction").
//!
//! All are 28 px tall (reactions 24), fully rounded, `type-small`, with the
//! states of [`crate::press`].

use gpui::{
    Div, ElementId, FontWeight, IntoElement, RenderOnce, Role, SharedString, Stateful, Toggled,
    Window, div, prelude::*, px,
};

use crate::icon::{self, Icon};
use crate::motion;
use crate::press::{Feel, Press, deeper, pressable_element};
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::space;
use crate::typography::{self, TypographyExt};

/// Chip height.
pub const HEIGHT: f32 = 28.0;
/// Reaction height (they sit under messages, so a step smaller).
pub const REACTION_HEIGHT: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Filter(bool),
    Removable,
    Reaction { mine: bool, count: usize },
    Icon(Icon),
}

/// A chip. Build it with [`chip`], [`removable_chip`], [`reaction`] or
/// [`icon_chip`].
#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    base: Stateful<Div>,
    press: Press,
    kind: Kind,
    label: SharedString,
}

pressable_element!(Chip);

fn new(id: impl Into<ElementId>, label: SharedString, kind: Kind) -> Chip {
    let id = id.into();
    Chip {
        base: div().id(id.clone()).role(Role::Button),
        id,
        press: Press::default(),
        kind,
        label,
    }
}

/// A filter chip showing `label`, `on` or off.
pub fn chip(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Chip {
    let label = label.into();
    let mut chip = new(id, label.clone(), Kind::Filter(on));
    chip.base = chip.base.aria_label(label);
    chip
}

/// A chosen thing showing `label` with a ×; screen readers hear
/// "Remove {label}".
pub fn removable_chip(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Chip {
    let label = label.into();
    let mut chip = new(id, label.clone(), Kind::Removable);
    chip.base = chip.base.aria_label(format!("Remove {label}"));
    chip
}

/// `emoji` and its `count`; `mine` when you are one of them. Name it for
/// screen readers with `aria_label` ("👍 3, including you").
pub fn reaction(
    id: impl Into<ElementId>,
    emoji: impl Into<SharedString>,
    count: usize,
    mine: bool,
) -> Chip {
    new(id, emoji.into(), Kind::Reaction { mine, count })
}

/// An icon-only chip named `label` (sits in a row of chips).
pub fn icon_chip(id: impl Into<ElementId>, icon: Icon, label: impl Into<SharedString>) -> Chip {
    let label = label.into();
    let mut chip = new(id, label.clone(), Kind::Icon(icon));
    chip.base = chip.base.aria_label(label);
    chip
}

impl RenderOnce for Chip {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let theme: Theme = cx.theme().clone();
        let c = theme.colors;
        let Self {
            id,
            base,
            press,
            kind,
            label,
        } = self;
        if let Some(focus) = &press.focus {
            let removable = matches!(kind, Kind::Removable);
            let label = label.clone();
            crate::focus::name_unless_named(
                focus,
                || {
                    if removable {
                        format!("chip:Remove {label}")
                    } else {
                        format!("chip:{label}")
                    }
                },
                cx,
            );
        }
        // Fill, border, text colour at rest; the border on hover.
        let (fill, border, fg, hover_border) = match kind {
            Kind::Filter(true) | Kind::Reaction { mine: true, .. } => (
                c.accent_solid.opacity(0.16),
                c.accent_solid,
                c.accent_text,
                c.accent_solid,
            ),
            Kind::Removable => (
                c.accent_solid.opacity(0.16),
                gpui::transparent_black(),
                c.accent_text,
                c.accent_solid,
            ),
            Kind::Filter(false) => (
                gpui::transparent_black(),
                c.border_subtle,
                c.text_secondary,
                c.border_strong,
            ),
            Kind::Reaction { .. } | Kind::Icon(_) => (
                c.bg_control,
                gpui::transparent_black(),
                c.text_secondary,
                c.border_strong,
            ),
        };
        let hover = if fill.a > 0.0 {
            deeper(fill, &theme)
        } else {
            c.bg_hover
        };
        let height = match kind {
            Kind::Reaction { .. } | Kind::Icon(_) => REACTION_HEIGHT,
            _ => HEIGHT,
        };
        let base = base
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(space::S1))
            .h(px(height))
            .px(px(match kind {
                Kind::Icon(_) => space::S2,
                Kind::Reaction { .. } => space::S2,
                _ => space::S3,
            }))
            .rounded_full()
            .border_1()
            .border_color(border)
            .bg(fill)
            .type_style(&typography::SMALL)
            .text_color(fg)
            .when_some(
                match kind {
                    Kind::Filter(on) => Some(on),
                    Kind::Reaction { mine, .. } => Some(mine),
                    _ => None,
                },
                |d, on| d.aria_toggled(if on { Toggled::True } else { Toggled::False }),
            );
        let base = match kind {
            Kind::Filter(_) => base.child(label),
            Kind::Removable => base
                .child(label)
                .child(icon::icon(Icon::X, fg).size(px(12.0))),
            Kind::Icon(ic) => base.child(icon::icon(ic, c.text_secondary)),
            Kind::Reaction { count, .. } => base
                .child(motion::hop_on_change(
                    gpui::ElementId::NamedChild(std::sync::Arc::new(id), "emoji".into()),
                    &count,
                    div().child(label),
                    window,
                    cx,
                ))
                .child(
                    div()
                        .type_style(&typography::CAPTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(count.to_string()),
                ),
        };
        let feel = Feel {
            hover,
            pressed: deeper(hover, &theme),
            hover_border: Some(hover_border),
            glow_on: if fill.a > 0.0 { fill } else { c.bg_hover },
            text: false,
        };
        press.wire(base, feel, &theme, window, cx)
    }
}
