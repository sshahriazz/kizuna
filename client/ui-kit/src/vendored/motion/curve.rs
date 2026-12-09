// Adapted from gpui-base 0.13.0, `src/animation.rs` (`unclamped_cubic_bezier`) and
// `src/motion/easing.rs` (`Easing::sample`), Copyright 2024 - 2026 Longbridge, Apache-2.0 (see
// `../LICENSE-APACHE` and `../NOTICE`). Changed for Kizuna: one `Copy` curve built from an
// easing token (cubic Bézier or linear, docs/04 §7.2.2) instead of the `Easing` enum with CSS
// keywords, steps, linear stops and closures; the solver is unchanged; progress that isn't a
// number samples as the end.

use crate::tokens::EasingToken;

/// An easing curve (docs/04 §7.2.2): a CSS `cubic-bezier` or linear. `Copy`, so policies that
/// hold one stay plain data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    bezier: Option<[f32; 4]>,
}

impl Curve {
    /// Constant rate (`ease-linear`, the reduced fade).
    pub const LINEAR: Self = Self { bezier: None };

    /// The curve an easing token names.
    #[must_use]
    pub const fn of(token: &EasingToken) -> Self {
        Self {
            bezier: token.cubic_bezier,
        }
    }

    /// Maps elapsed progress (clamped to 0..=1) through the curve. The output may leave 0..=1
    /// where a control point's y does (overshoot); clamp it where it drives an opacity.
    #[must_use]
    pub fn sample(self, progress: f32) -> f32 {
        let t = if progress.is_nan() {
            1.0
        } else {
            progress.clamp(0.0, 1.0)
        };
        match self.bezier {
            None => t,
            Some([x1, y1, x2, y2]) => solve(x1, y1, x2, y2, t),
        }
    }

    /// The curve as the function GPUI's `Animation::with_easing` takes.
    pub fn into_fn(self) -> impl Fn(f32) -> f32 + 'static {
        move |t| self.sample(t)
    }
}

/// y at elapsed progress `t` on the unit cubic Bézier through (x1, y1), (x2, y2).
fn solve(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    // Polynomial form of the unit bezier, where p0 = (0, 0) and p3 = (1, 1).
    let (cx, cy) = (3.0 * x1, 3.0 * y1);
    let (bx, by) = (3.0 * (x2 - x1) - cx, 3.0 * (y2 - y1) - cy);
    let (ax, ay) = (1.0 - cx - bx, 1.0 - cy - by);
    let sample_x = |s: f32| ((ax * s + bx) * s + cx) * s;
    let sample_y = |s: f32| ((ay * s + by) * s + cy) * s;
    let slope_x = |s: f32| (3.0 * ax * s + 2.0 * bx) * s + cx;

    // Solve `x(s) = t` for the curve parameter `s`: Newton first, bisection if it stalls.
    let mut s = t;
    for _ in 0..8 {
        let error = sample_x(s) - t;
        if error.abs() < 1e-6 {
            return sample_y(s);
        }
        let slope = slope_x(s);
        if slope.abs() < 1e-6 {
            break;
        }
        s = (s - error / slope).clamp(0.0, 1.0);
    }
    let (mut low, mut high) = (0.0, 1.0);
    let mut s = t;
    for _ in 0..32 {
        let x = sample_x(s);
        if (x - t).abs() < 1e-6 {
            break;
        }
        if x < t {
            low = s;
        } else {
            high = s;
        }
        s = (low + high) / 2.0;
    }
    sample_y(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> Curve {
        Curve {
            bezier: Some([x1, y1, x2, y2]),
        }
    }

    #[test]
    fn matches_the_css_ease_curve() {
        // Reference values of CSS `ease` (as gpui-base's own test).
        let ease = bezier(0.25, 0.1, 0.25, 1.0);
        for (t, want) in [
            (0.0, 0.0),
            (0.2, 0.295),
            (0.5, 0.802),
            (0.8, 0.976),
            (1.0, 1.0),
        ] {
            assert!((ease.sample(t) - want).abs() < 1e-3, "ease({t})");
        }
    }

    #[test]
    fn ends_are_exact_and_input_is_clamped() {
        let curve = bezier(0.2, 0.9, 0.3, 1.0);
        assert_eq!(curve.sample(-1.0), 0.0);
        assert!((curve.sample(2.0) - 1.0).abs() < 1e-5);
        assert!(
            (curve.sample(f32::NAN) - 1.0).abs() < 1e-5,
            "NaN samples as the end"
        );
        assert_eq!(Curve::LINEAR.sample(0.25), 0.25);
    }

    #[test]
    fn an_overshooting_curve_keeps_its_overshoot() {
        let back = bezier(0.3, 1.6, 0.6, 1.0);
        let peak = (0..=100)
            .map(|i| back.sample(i as f32 / 100.0))
            .fold(0.0, f32::max);
        assert!(peak > 1.0, "y > 1 control points overshoot, unclamped");
    }
}
