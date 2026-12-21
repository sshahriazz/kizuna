//! Token colours as GPUI colours, and how colours are laid over each other.

use gpui::{Hsla, Rgba, rgba};

use crate::tokens::Hex;

/// `0xRRGGBBAA` as a GPUI colour.
#[must_use]
pub fn hsla(hex: Hex) -> Hsla {
    rgba(hex).into()
}

/// A colour a person chose and the server stores as `0xRRGGBB` (a role's), opaque: the top
/// byte is ignored.
#[must_use]
pub fn stored(rrggbb: u32) -> Hsla {
    rgba(((rrggbb & 0x00ff_ffff) << 8) | 0xff).into()
}

/// `layer` composited over `below` (source-over, straight alpha, through RGB), as a state
/// layer is laid over a fill (`press`). Unlike [`crate::contrast::composite`] (8-bit, onto an
/// opaque surface, for contrast checks) the surface below may be translucent or absent. Over
/// nothing the layer is the fill; over a clear fill it keeps its own colour, so a layer never
/// fades through black.
#[must_use]
pub fn over(below: Option<Hsla>, layer: Hsla) -> Hsla {
    let Some(below) = below.filter(|b| b.a > 0.0) else {
        return layer;
    };
    if layer.a >= 1.0 {
        return layer;
    }
    if layer.a <= 0.0 {
        return below;
    }
    let (top, bottom) = (layer.to_rgb(), below.to_rgb());
    let a = top.a + bottom.a * (1.0 - top.a);
    let channel = |t: f32, b: f32| (t * top.a + b * bottom.a * (1.0 - top.a)) / a;
    Rgba {
        r: channel(top.r, bottom.r),
        g: channel(top.g, bottom.g),
        b: channel(top.b, bottom.b),
        a,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use gpui::hsla as color;

    use super::*;

    fn close(a: Hsla, b: Hsla) -> bool {
        let (a, b) = (a.to_rgb(), b.to_rgb());
        [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)]
            .iter()
            .all(|(x, y)| (x - y).abs() < 1e-3)
    }

    #[test]
    fn layers_compose_over_any_fill_and_from_clear_without_black() {
        let white = color(0.0, 0.0, 1.0, 1.0);
        let shade = color(0.6, 0.1, 0.2, 0.08);
        // Over nothing, or over a clear fill: the layer itself, not a darkened one.
        assert_eq!(over(None, shade), shade);
        assert_eq!(over(Some(gpui::transparent_black()), shade), shade);
        // Over an opaque fill: a step darker, still opaque.
        let hovered = over(Some(white), shade).to_rgb();
        let s = shade.to_rgb();
        assert!((hovered.a - 1.0).abs() < 1e-3);
        assert!((hovered.r - (s.r * 0.08 + 0.92)).abs() < 1e-3);
        // An opaque layer (a filled button's -hover fill) replaces.
        let solid = color(0.66, 0.8, 0.5, 1.0);
        assert_eq!(over(Some(white), solid), solid);
        // Over a translucent fill (a tint): denser, so the layer shows there too.
        let tint = color(0.66, 0.8, 0.5, 0.2);
        let both = over(Some(tint), shade);
        assert!(both.a > tint.a);
        assert!(!close(both, tint));
    }
}
