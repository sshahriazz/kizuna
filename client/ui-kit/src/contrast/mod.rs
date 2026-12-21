//! WCAG 2.2 contrast (docs/04 §2.3): text needs 4.5:1 and UI parts 3:1, or 7:1 and 4.5:1 in
//! the high-contrast themes. Translucent layers are composited onto the surface under them with
//! 8-bit alpha in gamma-encoded sRGB, as GPUI paints them. The pairs themselves are the
//! design's (`docs/design/contrast-report.txt`); the kit's contrast test checks every one.

use gpui::Hsla;

use crate::tokens::{ColorSet, Hex, Variant};

/// What a foreground is, which decides its minimum ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Text,
    /// Controls, the focus ring, presence shapes (WCAG 1.4.11 non-text contrast).
    Ui,
}

impl Kind {
    #[must_use]
    pub const fn minimum(self, variant: Variant) -> f64 {
        match (self, variant.is_high_contrast()) {
            (Self::Text, false) => 4.5,
            (Self::Text, true) => 7.0,
            (Self::Ui, false) => 3.0,
            (Self::Ui, true) => 4.5,
        }
    }
}

/// `fg` laid over the opaque `bg`.
#[must_use]
pub fn composite(fg: Hex, bg: Hex) -> Hex {
    let alpha = f64::from(fg & 0xff) / 255.0;
    let mix = |shift: u32| {
        let f = f64::from((fg >> shift) & 0xff);
        let b = f64::from((bg >> shift) & 0xff);
        // In 0..=255 by construction.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let channel = (alpha * f + (1.0 - alpha) * b).round() as u32;
        channel << shift
    };
    mix(24) | mix(16) | mix(8) | 0xff
}

/// The colour of a stack of layers written top first, `a@b@c`: `a` over `b` over `c`.
/// `None` if a name is not a colour token.
#[must_use]
pub fn layered(stack: &str, colors: &ColorSet<[Hex; 4]>, variant: Variant) -> Option<Hex> {
    let mut layers = stack.rsplit('@');
    let base = colors.get(layers.next()?)?[variant.index()];
    layers.try_fold(composite(base, 0x0000_00ff), |under, name| {
        Some(composite(colors.get(name)?[variant.index()], under))
    })
}

/// Relative luminance of an sRGB colour (alpha ignored).
#[must_use]
pub fn relative_luminance(hex: Hex) -> f64 {
    let channel = |shift: u32| {
        let c = f64::from((hex >> shift) & 0xff) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(24) + 0.7152 * channel(16) + 0.0722 * channel(8)
}

/// The contrast ratio of two opaque colours, 1 to 21.
#[must_use]
pub fn ratio(a: Hex, b: Hex) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The contrast ratio of two opaque colours as they are drawn (a theme's, or one a person
/// chose), 1 to 21: for parts whose colour is only known at run time (a role's dot).
#[must_use]
pub fn drawn_ratio(a: Hsla, b: Hsla) -> f64 {
    let luminance = |c: Hsla| {
        let rgb = c.to_rgb();
        let channel = |v: f32| {
            let v = f64::from(v.clamp(0.0, 1.0));
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(rgb.r) + 0.7152 * channel(rgb.g) + 0.0722 * channel(rgb.b)
    };
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_matches_wcag_reference_points() {
        assert!((ratio(0xffff_ffff, 0x0000_00ff) - 21.0).abs() < 1e-9);
        assert!((ratio(0x7777_77ff, 0x7777_77ff) - 1.0).abs() < 1e-9);
        // #767676 on white is the classic 4.54:1.
        assert!((ratio(0x7676_76ff, 0xffff_ffff) - 4.54).abs() < 0.01);
    }

    #[test]
    fn half_black_over_white_is_mid_grey() {
        assert_eq!(composite(0x0000_0080, 0xffff_ffff), 0x7f7f_7fff);
    }

    #[test]
    fn minimums_rise_in_high_contrast() {
        for variant in Variant::ALL {
            let high = variant.is_high_contrast();
            assert_eq!(Kind::Text.minimum(variant), if high { 7.0 } else { 4.5 });
            assert_eq!(Kind::Ui.minimum(variant), if high { 4.5 } else { 3.0 });
        }
    }
}
