//! Icon micro-animations (docs/04 §8.6): the one-shot moments as SVG poses over time, and how
//! each plays. K10's `IconMoment` leaf view plays them through [`play`] (`with_animations`
//! setting the SVG's transformation each frame, a new element ID per play so it starts from
//! zero); the loops (`search`, `loader`) are [`super::loops`]. Scale never passes 1, movement
//! stays within `icon_max_move`, and under reduce motion a moving moment tints instead
//! ([`moment_tint`]) while the others are drawn at their end at once.

use std::f32::consts::{FRAC_1_SQRT_2, PI};
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, ElementId, IntoElement, Pixels, Point, Svg,
    Transformation, point, radians, size,
};

use super::{Cost, change, enter};
use crate::theme::Motion;
use crate::tokens::Bell;
use crate::vendored::motion::{Curve, Timing};

/// The send arrow's alpha at the far end of its nudge (§8.6: 1 → 0.85 → 1).
pub const SEND_ALPHA: f32 = 0.85;

/// A one-shot icon moment (§8.6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Moment {
    /// You sent: the plane nudges along its heading and back.
    Send,
    /// Something landed in your inbox: a dip and back.
    Inbox,
    /// Notifications back on: a swing about where the bell hangs. `hang` is the pivot minus
    /// the icon's centre, in pixels at the drawn size (K10 has the pivot).
    Bell { hang: Point<Pixels> },
    /// A confirm check (and copy's check) grows in.
    Check,
    /// Pinned or saved: the filled glyph presses in; `turn` also turns it (the pin).
    Press { turn: bool },
    /// A disclosure turns to collapsed (`collapse`) or back.
    Chevron { collapse: bool },
}

/// What a moment becomes under reduce motion (§7.2.5, §8.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reduced {
    /// The icon turns `accent-text` and back ([`moment_tint`]); it never moves.
    Tint,
    /// Drawn at its end at once.
    AtEnd,
}

/// An icon's pose: what an SVG `Transformation` holds, readable (GPUI's fields are private).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub translate: Point<Pixels>,
    /// Uniform scale, about the centre.
    pub scale: f32,
    /// Clockwise, about the centre.
    pub degrees: f32,
    pub alpha: f32,
}

impl Pose {
    pub const REST: Self = Self {
        translate: Point {
            x: Pixels::ZERO,
            y: Pixels::ZERO,
        },
        scale: 1.0,
        degrees: 0.0,
        alpha: 1.0,
    };

    /// The SVG transformation that draws it.
    #[must_use]
    pub fn transformation(self) -> Transformation {
        Transformation::scale(size(self.scale, self.scale))
            .with_translation(self.translate)
            .with_rotation(radians(self.degrees.to_radians()))
            .with_alpha(self.alpha)
    }
}

impl Moment {
    /// The moment's phases (one or two), each a timing from the tokens.
    #[must_use]
    pub fn phases(self, m: &Motion) -> Vec<Timing> {
        let d = &m.duration;
        match self {
            Self::Send => vec![enter(m, d.small), change(m, d.medium)],
            Self::Inbox => vec![enter(m, d.micro), change(m, d.small)],
            Self::Bell { .. } => vec![Timing::new(m.icon.duration_swing, Curve::LINEAR)],
            Self::Check => vec![enter(m, d.micro)],
            Self::Press { .. } => vec![enter(m, d.small)],
            Self::Chevron { .. } => vec![change(m, d.small)],
        }
    }

    #[must_use]
    pub const fn under_reduce(self) -> Reduced {
        match self {
            Self::Send | Self::Inbox | Self::Bell { .. } => Reduced::Tint,
            Self::Check | Self::Press { .. } | Self::Chevron { .. } => Reduced::AtEnd,
        }
    }

    /// The cost of one play: a leaf of its own (a moment in a message row rides on the row).
    #[must_use]
    pub const fn cost(self) -> Cost {
        Cost::Leaf
    }

    /// The pose in `phase` at eased progress `t` (0–1). `bell` is the identity's variant.
    #[must_use]
    pub fn pose(self, m: &Motion, bell: Bell, phase: usize, t: f32) -> Pose {
        let icon = &m.icon;
        let rest = Pose::REST;
        match self {
            Self::Send => {
                let out = send_out(m);
                let (k, alpha) = if phase == 0 {
                    (t, 1.0 + (SEND_ALPHA - 1.0) * t)
                } else {
                    (1.0 - t, SEND_ALPHA + (1.0 - SEND_ALPHA) * t)
                };
                Pose {
                    translate: point(out.x * k, out.y * k),
                    alpha: alpha.clamp(0.0, 1.0),
                    ..rest
                }
            }
            Self::Inbox => {
                let k = if phase == 0 { t } else { 1.0 - t };
                Pose {
                    translate: point(Pixels::ZERO, icon.dip * k),
                    ..rest
                }
            }
            Self::Bell { hang } => {
                let degrees = match bell {
                    Bell::Swing => icon.swing * (1.0 - t).powi(2) * (5.0 * PI * t).sin(),
                    Bell::Tick => tick(icon.swing, t),
                };
                about(hang, degrees)
            }
            Self::Check => Pose {
                scale: grow(icon.grow_from, t),
                alpha: t.clamp(0.0, 1.0),
                ..rest
            },
            Self::Press { turn } => Pose {
                scale: grow(icon.press_from, t),
                degrees: if turn {
                    icon.press_turn * (1.0 - t)
                } else {
                    0.0
                },
                ..rest
            },
            Self::Chevron { collapse } => Pose {
                degrees: icon.turn * if collapse { t } else { 1.0 - t },
                ..rest
            },
        }
    }

    /// Its pose when the moment is over (also what reduce motion draws for `AtEnd`).
    #[must_use]
    pub fn end(self, m: &Motion, bell: Bell) -> Pose {
        let last = self.phases(m).len().saturating_sub(1);
        self.pose(m, bell, last, 1.0)
    }
}

/// From `from` to full size; never past it, even where the curve overshoots (§8.6).
fn grow(from: f32, t: f32) -> f32 {
    (from + (1.0 - from) * t).min(1.0)
}

/// The send nudge's far point: `icon-nudge` along the plane's 45° heading (up and right).
fn send_out(m: &Motion) -> Point<Pixels> {
    let along = m.icon.nudge * FRAC_1_SQRT_2;
    point(along, -along)
}

/// The `tick` bell: three equal ticks of `swing` (one way, back, the first way again), then
/// rest, with no easing.
fn tick(swing: f32, t: f32) -> f32 {
    match (t.clamp(0.0, 1.0) * 4.0) as u32 {
        0 | 2 => swing,
        1 => -swing,
        _ => 0.0,
    }
}

/// A rotation by `degrees` about a pivot `hang` away from the centre: the rotation plus the
/// translation (p − c) − R(θ)(p − c) (§8.6).
fn about(hang: Point<Pixels>, degrees: f32) -> Pose {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let turned = point(hang.x * cos - hang.y * sin, hang.x * sin + hang.y * cos);
    Pose {
        translate: point(hang.x - turned.x, hang.y - turned.y),
        degrees,
        ..Pose::REST
    }
}

/// A moving moment's reduce-motion tint at `elapsed` of its play: 0 → 1 over `duration-tint`,
/// held for `duration-tint-hold`, back over `duration-tint` (0: at once). Mix `accent-text`
/// over the icon's colour by it; `None` once it is over.
#[must_use]
pub fn moment_tint(m: &Motion, elapsed: Duration) -> Option<f32> {
    let fade = m.icon.duration_tint;
    let hold = m.icon.duration_tint_hold;
    let ratio = |d: Duration| {
        if fade.is_zero() {
            1.0
        } else {
            (d.as_secs_f32() / fade.as_secs_f32()).min(1.0)
        }
    };
    if elapsed < fade {
        return Some(ratio(elapsed));
    }
    if elapsed < fade + hold {
        return Some(1.0);
    }
    let after_hold = elapsed - (fade + hold);
    (after_hold < fade).then(|| 1.0 - ratio(after_hold))
}

/// Plays `moment` on `icon` once (`id` changes per play, so each play starts from zero). With
/// zero times (motion zeroed) it is drawn at its end; under reduce motion GPUI draws the last
/// phase's end. A moment that tints under reduce motion needs the caller's tint as well.
pub fn play(
    icon: Svg,
    id: impl Into<ElementId>,
    moment: Moment,
    m: &Motion,
    bell: Bell,
) -> AnyElement {
    let phases = moment.phases(m);
    if phases.iter().any(Timing::is_instant) {
        return icon
            .with_transformation(moment.end(m, bell).transformation())
            .into_any_element();
    }
    let curves: Vec<Curve> = phases.iter().map(|p| p.curve).collect();
    let animations = phases.iter().map(|p| Animation::new(p.duration)).collect();
    let m = *m;
    icon.with_animations(id, animations, move |icon, phase, linear| {
        let t = curves.get(phase).map_or(linear, |c| c.sample(linear));
        icon.with_transformation(moment.pose(&m, bell, phase, t).transformation())
    })
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    fn motions() -> Vec<Motion> {
        Identity::ALL
            .iter()
            .map(|i| Theme::new(*i, Variant::Light, Density::Comfortable, 1.0).motion)
            .collect()
    }

    fn moments() -> [Moment; 7] {
        let hang = point(Pixels::ZERO, Pixels::ZERO);
        [
            Moment::Send,
            Moment::Inbox,
            Moment::Bell { hang },
            Moment::Check,
            Moment::Press { turn: true },
            Moment::Chevron { collapse: true },
            Moment::Chevron { collapse: false },
        ]
    }

    #[test]
    fn moments_never_grow_past_one_and_move_within_the_icon_limit() {
        for m in &motions() {
            let limit = m.rules.icon_max_move;
            let widest = m
                .icon
                .swing
                .max(m.icon.turn.abs())
                .max(m.icon.press_turn.abs());
            for bell in [Bell::Swing, Bell::Tick] {
                for moment in moments() {
                    for phase in 0..moment.phases(m).len() {
                        for step in 0..=40 {
                            let pose = moment.pose(m, bell, phase, step as f32 / 40.0);
                            assert!(pose.scale <= 1.0 && pose.scale > 0.0, "{moment:?}");
                            assert!((0.0..=1.0).contains(&pose.alpha), "{moment:?}");
                            let moved = pose.translate.x.abs().max(pose.translate.y.abs());
                            assert!(moved <= limit, "{moment:?} moved {moved:?}");
                            assert!(pose.degrees.abs() <= widest + 1e-3, "{moment:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn moments_end_at_rest_except_the_collapsed_chevron() {
        for m in &motions() {
            for moment in moments() {
                let end = moment.end(m, Bell::Swing);
                if moment == (Moment::Chevron { collapse: true }) {
                    assert_eq!(end.degrees, m.icon.turn);
                } else {
                    assert!(end.degrees.abs() < 1e-3, "{moment:?}");
                    assert_eq!((end.scale, end.alpha), (1.0, 1.0), "{moment:?}");
                }
            }
        }
    }

    #[test]
    fn the_bell_turns_about_where_it_hangs() {
        let m = &motions()[0];
        let hang = point(Pixels::ZERO, -m.icon.dip);
        let pose = Moment::Bell { hang }.pose(m, Bell::Swing, 0, 0.1);
        assert!(pose.degrees > 0.0 && pose.translate.x != Pixels::ZERO);
    }

    #[test]
    fn a_reduced_moment_tints_in_holds_and_tints_out() {
        for m in &motions() {
            let fade = m.icon.duration_tint;
            let hold = m.icon.duration_tint_hold;
            assert_eq!(moment_tint(m, fade + hold / 2), Some(1.0));
            assert_eq!(moment_tint(m, fade * 2 + hold), None);
            assert_eq!(moment_tint(&m.zeroed(), Duration::ZERO), None);
        }
        let hang = point(Pixels::ZERO, Pixels::ZERO);
        assert_eq!(Moment::Bell { hang }.under_reduce(), Reduced::Tint);
        assert_eq!(Moment::Check.under_reduce(), Reduced::AtEnd);
    }
}
