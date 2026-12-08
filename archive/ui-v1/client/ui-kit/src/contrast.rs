//! WCAG 2.2 contrast checker for the semantic colours (§2.3).
//!
//! Text needs 4.5:1 (7:1 in high contrast); controls, focus ring and presence
//! shapes need 3:1 (4.5:1 in high contrast). The test fails CI on any miss.

use crate::tokens::{Hex, Variant, color_token};

/// What a foreground is, which decides the minimum ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// Controls, focus ring, presence shapes (WCAG 1.4.11 non-text contrast).
    Ui,
}

impl Kind {
    #[must_use]
    pub const fn minimum(self, variant: Variant) -> f64 {
        match (self, matches!(variant, Variant::HighContrast)) {
            (Self::Text, false) => 4.5,
            (Self::Text, true) => 7.0,
            (Self::Ui, false) => 3.0,
            (Self::Ui, true) => 4.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Check {
    pub fg: &'static str,
    pub bg: &'static str,
    /// The surface a translucent `bg` (a state layer) is laid over.
    pub on: &'static str,
    pub kind: Kind,
}

const fn text(fg: &'static str, bg: &'static str) -> Check {
    Check {
        fg,
        bg,
        on: "bg-app",
        kind: Kind::Text,
    }
}
const fn ui(fg: &'static str, bg: &'static str) -> Check {
    Check {
        fg,
        bg,
        on: "bg-app",
        kind: Kind::Ui,
    }
}
/// `fg` text on the state layer `bg` laid over the surface `on`.
const fn text_on(fg: &'static str, bg: &'static str, on: &'static str) -> Check {
    Check {
        fg,
        bg,
        on,
        kind: Kind::Text,
    }
}

/// Every pairing the design relies on (docs/design/contrast-report.txt).
pub const CHECKS: &[Check] = &[
    text("text-primary", "bg-app"),
    text("text-primary", "bg-sidebar"),
    text("text-primary", "bg-raised"),
    text("text-secondary", "bg-app"),
    text("text-secondary", "bg-sidebar"),
    text("text-muted", "bg-app"),
    text("text-muted", "bg-sidebar"),
    text("text-primary", "bg-selected"),
    text("text-primary", "bg-hover"),
    text_on("text-primary", "bg-hover", "bg-sidebar"),
    text_on("text-muted", "bg-hover", "bg-sidebar"),
    text("text-primary", "bg-pressed"),
    text("text-secondary", "bg-control"),
    text_on("text-primary", "bg-selected", "bg-sidebar"),
    text_on("text-muted", "bg-selected", "bg-sidebar"),
    text("text-muted", "bg-raised"),
    text("text-primary", "bg-overlay"),
    text("text-muted", "bg-overlay"),
    text("text-muted", "bg-sunken"),
    text("accent-text", "bg-app"),
    text("text-on-accent", "accent-solid"),
    text("text-on-accent", "accent-solid-hover"),
    text("mention-text", "mention-bg"),
    text("success-text", "bg-app"),
    text("warning-text", "bg-app"),
    text("danger-text", "bg-app"),
    text("text-on-danger", "danger-solid"),
    text("text-on-danger", "danger-solid-hover"),
    text("text-on-avatar", "avatar-1"),
    text("text-on-avatar", "avatar-2"),
    text("text-on-avatar", "avatar-3"),
    text("text-on-avatar", "avatar-4"),
    text("text-on-avatar", "avatar-5"),
    text("text-on-avatar", "avatar-6"),
    text("text-on-avatar", "avatar-7"),
    text("text-on-avatar", "avatar-8"),
    ui("border-control", "bg-app"),
    ui("focus-ring", "bg-app"),
    ui("accent-solid", "bg-app"),
    ui("presence-online", "bg-sidebar"),
    ui("presence-idle", "bg-sidebar"),
    ui("presence-dnd", "bg-sidebar"),
    ui("presence-offline", "bg-sidebar"),
];

/// `fg` laid over the opaque `bg` (alpha compositing in sRGB, as GPUI draws).
#[must_use]
pub fn composite(fg: Hex, bg: Hex) -> Hex {
    let alpha = f64::from(fg & 0xff) / 255.0;
    let mix = |shift: u32| {
        let f = f64::from((fg >> shift) & 0xff);
        let b = f64::from((bg >> shift) & 0xff);
        // In 0..=255 by construction.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = (alpha * f + (1.0 - alpha) * b).round() as u32;
        v << shift
    };
    mix(24) | mix(16) | mix(8) | 0xff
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

/// WCAG contrast ratio between two colours, 1.0 ..= 21.0.
#[must_use]
pub fn contrast_ratio(a: Hex, b: Hex) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outcome {
    pub check: Check,
    pub ratio: f64,
    pub minimum: f64,
}

impl Outcome {
    #[must_use]
    pub fn passes(&self) -> bool {
        self.ratio >= self.minimum
    }
}

/// Runs every [`CHECKS`] pairing in `variant`.
///
/// # Panics
/// If a check names a token that does not exist (a test covers this).
#[must_use]
pub fn audit(variant: Variant) -> Vec<Outcome> {
    CHECKS
        .iter()
        .map(|&check| {
            let value = |name: &str| {
                color_token(name)
                    .unwrap_or_else(|| panic!("unknown colour token {name}"))
                    .value(variant)
            };
            // Translucent layers are measured where they are drawn.
            let bg = composite(value(check.bg), value(check.on));
            let fg = composite(value(check.fg), bg);
            Outcome {
                check,
                ratio: contrast_ratio(fg, bg),
                minimum: check.kind.minimum(variant),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_matches_wcag_reference_points() {
        assert!((contrast_ratio(0xffffffff, 0x000000ff) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio(0x777777ff, 0x777777ff) - 1.0).abs() < 1e-9);
        // #767676 on white is the classic 4.54:1.
        assert!((contrast_ratio(0x767676ff, 0xffffffff) - 4.54).abs() < 0.01);
    }

    #[test]
    fn every_theme_passes_aa_and_high_contrast_passes_7_to_1() {
        let mut failures = Vec::new();
        for variant in Variant::ALL {
            for o in audit(variant) {
                if !o.passes() {
                    failures.push(format!(
                        "{}: {} on {} is {:.2}:1, needs {}",
                        variant.id(),
                        o.check.fg,
                        o.check.bg,
                        o.ratio,
                        o.minimum
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
        assert_eq!(
            CHECKS.len() * Variant::ALL.len(),
            129,
            "the documented 129 checks"
        );
    }

    /// Something on its way (`PENDING_OPACITY`) still reads: every text
    /// colour, faded, on `bg-app`, in every theme.
    #[test]
    fn pending_text_still_passes() {
        let mut failures = Vec::new();
        for variant in Variant::ALL {
            let value = |name: &str| color_token(name).expect("a token").value(variant);
            let bg = value("bg-app");
            for fg in [
                "text-primary",
                "text-secondary",
                "text-muted",
                "accent-text",
            ] {
                let hex = value(fg);
                // In 0..=255 by construction.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let alpha = (f64::from(hex & 0xff) * f64::from(crate::tokens::PENDING_OPACITY))
                    .round() as u32;
                let ratio = contrast_ratio(composite((hex & 0xffff_ff00) | alpha, bg), bg);
                let minimum = Kind::Text.minimum(variant);
                if ratio < minimum {
                    failures.push(format!(
                        "{}: {fg} pending is {ratio:.2}:1, needs {minimum}",
                        variant.id()
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn ratios_match_the_design_report() {
        let light = audit(Variant::Light);
        assert!(
            (light[0].ratio - 15.74).abs() < 0.01,
            "text-primary on bg-app"
        );
        assert!(
            (light[20].ratio - 5.05).abs() < 0.01,
            "text-on-accent on accent-solid"
        );
    }
}
