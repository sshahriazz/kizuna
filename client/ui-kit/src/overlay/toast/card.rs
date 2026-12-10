//! One toast's card (docs/04 §9.9 *Toast*): the overlay surface (or a status's `-bg` with its
//! `-border` edge, a `line-tone` bar in its `-solid` inside the left edge and its icon at
//! `size-icon-md` in its `-text`), `radius-toast`, `shadow-3`, padded `space-3` × `space-4`;
//! the message in `body` `text-primary`, wrapping; an optional Small soft action; an `x` icon
//! button at `size-tool`. A live card is a live region: a status read politely, or an alert
//! (an error) read at once.

use gpui::{
    AnyElement, Div, ElementId, InteractiveElement as _, ParentElement as _, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, div,
};

use super::ToastTone;
use crate::Theme;
use crate::TypographyExt as _;
use crate::icon::{IconSize, icon};
use crate::overlay::Kind;
use crate::overlay::surface::edge;
use crate::press::{Politeness, live};

/// What a card shows.
pub(super) struct Card {
    pub id: ElementId,
    pub message: SharedString,
    pub tone: ToastTone,
    /// Its action (a Small soft button, `on_tone` on a status fill).
    pub action: Option<AnyElement>,
    /// Its × (an icon button at `size-tool`).
    pub close: AnyElement,
    /// A live region (a held still in the Gallery isn't).
    pub live: bool,
}

/// The card.
pub(super) fn card(c: Card, theme: &Theme) -> Stateful<Div> {
    let colors = &theme.colors;
    let toned = c.tone.tone().map(|t| *theme.tone(t));
    let (fill, line) = match &toned {
        Some(t) => (t.bg, t.border),
        None => (colors.bg_overlay, edge(Kind::Toast, theme)),
    };
    let radius = theme.radius.toast;
    let bar = toned.map(|t| {
        div()
            .absolute()
            .left_0()
            .top(radius)
            .bottom(radius)
            .w(theme.line.tone)
            .bg(t.solid)
    });
    let glyph = c.tone.icon().map(|(glyph, colour)| {
        div()
            .flex_none()
            .child(icon(glyph).icon_size(IconSize::Md).color(colour))
    });
    let el = div()
        .id(c.id)
        .relative()
        .w_full()
        .flex()
        .items_start()
        .gap(theme.space.s3)
        .py(theme.space.s3)
        .px(theme.space.s4)
        .rounded(radius)
        .bg(fill)
        .border(theme.line.edge)
        .border_color(line)
        .shadow(theme.elevation(Kind::Toast.elevation()).to_vec())
        .children(bar)
        .children(glyph)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .type_style(&theme.text.body)
                .text_color(colors.text_primary)
                .child(c.message.clone()),
        )
        .children(c.action.map(|a| div().flex_none().child(a)))
        .child(div().flex_none().child(c.close));
    let role = c.tone.role();
    let el = el.role(role).aria_label(c.message);
    if c.live {
        live(el, c.tone.politeness())
    } else {
        el
    }
}

impl ToastTone {
    /// What screen readers hear it as: an error is an alert, the rest a status.
    pub(super) const fn role(self) -> Role {
        match self {
            Self::Danger => Role::Alert,
            _ => Role::Status,
        }
    }

    /// How a live card is read out: an error at once, the rest politely.
    pub(super) const fn politeness(self) -> Politeness {
        match self {
            Self::Danger => Politeness::Assertive,
            _ => Politeness::Polite,
        }
    }
}
