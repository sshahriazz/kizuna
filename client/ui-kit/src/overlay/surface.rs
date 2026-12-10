//! The surfaces K16's overlays are drawn on (docs/04 §9.9's table, §4.1): `bg-overlay`, their
//! level's edge (`border-edge`; `border-strong` in high contrast) at `line-edge`, and their
//! level's shadow. Each overlay adds its own radius, padding and width. The rules inside them
//! (under a dialog's or sheet's header, over its footer) are `line-divider` in `border-subtle`.

use gpui::{Div, Hsla, Pixels, Styled as _, Window, div};

use super::Kind;
use crate::Theme;

/// The edge colour of a `kind` overlay's surface.
#[must_use]
pub(crate) fn edge(kind: Kind, theme: &Theme) -> Hsla {
    theme
        .edge(kind.elevation())
        .unwrap_or(theme.colors.border_edge)
}

/// A `kind` overlay's surface: fill, shadow, and the edge on every side. Sheets draw their
/// edge on their inner side only ([`fill`] and their own border).
#[must_use]
pub(crate) fn surface(kind: Kind, theme: &Theme) -> Div {
    fill(kind, theme)
        .border(theme.line.edge)
        .border_color(edge(kind, theme))
}

/// A `kind` overlay's fill and shadow, with no edge.
#[must_use]
pub(crate) fn fill(kind: Kind, theme: &Theme) -> Div {
    div()
        .bg(theme.colors.bg_overlay)
        .shadow(theme.elevation(kind.elevation()).to_vec())
}

/// A rule across a panel: `line-divider` in `border-subtle`, its full width.
#[must_use]
pub(crate) fn rule(theme: &Theme) -> Div {
    div()
        .flex_none()
        .w_full()
        .h(theme.line.divider)
        .bg(theme.colors.border_subtle)
}

/// The tallest a popover or dialog stands: 85 % of the window (`overlay-max-height-fraction`).
#[must_use]
pub(crate) fn max_height(window: &Window, theme: &Theme) -> Pixels {
    window.viewport_size().height * theme.layout.overlay_max_height_fraction
}
