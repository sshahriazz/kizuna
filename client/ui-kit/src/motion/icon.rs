//! Icon micro-animations (docs/04 §8.6): the one-shot moments as SVG poses over time. K10's
//! `IconMoment` leaf view plays them with a caller-owned [`MomentPlayer`](super::MomentPlayer)
//! (kept with the row or view, so scrolling back never replays), setting the SVG's
//! transformation from each sample; the loops (`search`, `loader`) are [`super::loops`]. Scale
//! never passes 1, movement stays within `icon_max_move`, and under reduce motion a moving
//! moment tints instead ([`moment_tint`]) while the others are drawn at their end at once.

use std::f32::consts::PI;
use std::time::Duration;

use gpui::{Pixels, Point, Transformation, point, radians, size};

use super::{Cost, change, enter, exit};
use crate::theme::Motion;
use crate::tokens::{Bell, ICON_PIVOTS};
use crate::vendored::motion::{Curve, Timing};

/// A one-shot icon moment (§8.6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Moment {
    /// You sent: the plane nudges along its heading and back.
    Send,
    /// Something landed in your inbox: a dip and back.
    Inbox,
    /// Notifications back on: a swing about where the bell hangs. `hang` is the pivot minus
    /// the icon's centre, in pixels at the drawn size: make it with [`Moment::bell`].
    Bell { hang: Point<Pixels> },
    /// A confirm check (and copy's check) grows in.
    Check,
    /// Unticked: the check fades out where it is, with no scale (§8.6).
    Uncheck,
    /// Pinned or saved: the filled glyph presses in; `turn` also turns it (the pin).
    Press { turn: bool },
    /// A disclosure turns to collapsed (`collapse`) or back.
    Chevron { collapse: bool },
}

/// What a moment becomes under reduce motion (§7.2.5, §8.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReducedMoment {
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
    /// The bell's swing for an icon drawn at `size`, turning about where the bell hangs (the
    /// `bell` pivot, `ICON_PIVOTS`).
    #[must_use]
    pub fn bell(size: Pixels) -> Self {
        let [x, y] = ICON_PIVOTS.bell;
        Self::Bell {
            hang: point(size * (x - 0.5), size * (y - 0.5)),
        }
    }

    /// The moment's phases (one or two), each a timing from the tokens.
    #[must_use]
    pub fn phases(self, m: &Motion) -> Vec<Timing> {
        let d = &m.duration;
        match self {
            Self::Send => vec![enter(m, d.small), change(m, d.medium)],
            Self::Inbox => vec![enter(m, d.micro), change(m, d.small)],
            Self::Bell { .. } => vec![Timing::new(m.icon.duration_swing, Curve::LINEAR)],
            Self::Check => vec![enter(m, d.micro)],
            Self::Uncheck => vec![exit(m, d.micro)],
            Self::Press { .. } => vec![enter(m, d.small)],
            Self::Chevron { .. } => vec![change(m, d.small)],
        }
    }

    #[must_use]
    pub const fn under_reduce(self) -> ReducedMoment {
        match self {
            Self::Send | Self::Inbox | Self::Bell { .. } => ReducedMoment::Tint,
            Self::Check | Self::Uncheck | Self::Press { .. } | Self::Chevron { .. } => {
                ReducedMoment::AtEnd
            }
        }
    }

    /// The whole play: its phases one after another.
    #[must_use]
    pub fn length(self, m: &Motion) -> Duration {
        self.phases(m)
            .iter()
            .fold(Duration::ZERO, |sum, p| sum.saturating_add(p.length()))
    }

    /// Any phase with no time (motion zeroed): the moment is drawn at its end at once.
    #[must_use]
    pub fn is_instant(self, m: &Motion) -> bool {
        self.phases(m).iter().any(Timing::is_instant)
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
                // Out: k 0 → 1, back: 1 → 0; the alpha dips by k toward `icon-send-alpha`.
                let k = if phase == 0 { t } else { 1.0 - t };
                let alpha = 1.0 - (1.0 - icon.send_alpha) * k;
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
            Self::Uncheck => Pose {
                alpha: (1.0 - t).clamp(0.0, 1.0),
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

/// The send nudge's far point: `icon-nudge` along each of x and −y, the plane's heading as the
/// D0 pages draw it (§8.6).
fn send_out(m: &Motion) -> Point<Pixels> {
    point(m.icon.nudge, -m.icon.nudge)
}

/// The `tick` bell: three equal ticks of `swing` (one way, back, the first way again), then
/// rest, linear: 0 → +swing at 1/6 → −swing at 1/2 → +swing at 5/6 → 0 at the end.
fn tick(swing: f32, t: f32) -> f32 {
    const STOPS: [(f32, f32); 5] = [
        (0.0, 0.0),
        (1.0 / 6.0, 1.0),
        (0.5, -1.0),
        (5.0 / 6.0, 1.0),
        (1.0, 0.0),
    ];
    let t = t.clamp(0.0, 1.0);
    let k = STOPS.windows(2).find(|w| t <= w[1].0).map_or(0.0, |w| {
        let ((t0, a), (t1, b)) = (w[0], w[1]);
        a + (b - a) * (t - t0) / (t1 - t0)
    });
    swing * k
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    fn themes() -> Vec<Theme> {
        let mut all = Vec::new();
        for identity in Identity::ALL {
            for density in [Density::Compact, Density::Comfortable] {
                all.push(Theme::new(identity, Variant::Light, density, 1.0));
            }
        }
        all
    }

    fn motions() -> Vec<Motion> {
        themes().into_iter().map(|t| t.motion).collect()
    }

    /// Every icon size a bell may be drawn at.
    fn icon_sizes(theme: &Theme) -> [Pixels; 6] {
        let s = &theme.size;
        [
            s.icon_xs,
            s.icon_sm,
            s.icon_md,
            s.icon_control,
            s.icon_lg,
            s.icon_xl,
        ]
    }

    fn moments(theme: &Theme) -> Vec<Moment> {
        let mut all = vec![
            Moment::Send,
            Moment::Inbox,
            Moment::Check,
            Moment::Uncheck,
            Moment::Press { turn: true },
            Moment::Chevron { collapse: true },
            Moment::Chevron { collapse: false },
        ];
        all.extend(icon_sizes(theme).map(Moment::bell));
        all
    }

    #[test]
    fn moments_never_grow_past_one_and_move_within_the_icon_limit() {
        for theme in &themes() {
            let m = &theme.motion;
            let limit = m.rules.icon_max_move;
            let widest = m
                .icon
                .swing
                .max(m.icon.turn.abs())
                .max(m.icon.press_turn.abs());
            for bell in [Bell::Swing, Bell::Tick] {
                for moment in moments(theme) {
                    for phase in 0..moment.phases(m).len() {
                        for step in 0..=60 {
                            let pose = moment.pose(m, bell, phase, step as f32 / 60.0);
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
    fn moments_end_at_rest_except_the_collapsed_chevron_and_the_uncheck() {
        for theme in &themes() {
            let m = &theme.motion;
            for moment in moments(theme) {
                let end = moment.end(m, Bell::Swing);
                match moment {
                    Moment::Chevron { collapse: true } => assert_eq!(end.degrees, m.icon.turn),
                    Moment::Uncheck => assert_eq!((end.scale, end.alpha), (1.0, 0.0)),
                    _ => {
                        assert!(end.degrees.abs() < 1e-3, "{moment:?}");
                        assert_eq!((end.scale, end.alpha), (1.0, 1.0), "{moment:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_send_nudge_moves_its_full_nudge_along_each_axis() {
        for m in &motions() {
            let out = Moment::Send.pose(m, Bell::Swing, 0, 1.0);
            assert_eq!(out.translate, point(m.icon.nudge, -m.icon.nudge));
            assert!((out.alpha - m.icon.send_alpha).abs() < 1e-6, "the token");
        }
    }

    #[test]
    fn the_tick_bell_is_linear_through_its_three_ticks() {
        let s = 10.0;
        let close = |a: f32, b: f32| (a - b).abs() < 1e-4;
        for (t, want) in [
            (0.0, 0.0),
            (1.0 / 12.0, s / 2.0),
            (1.0 / 6.0, s),
            (1.0 / 3.0, 0.0),
            (0.5, -s),
            (2.0 / 3.0, 0.0),
            (5.0 / 6.0, s),
            (11.0 / 12.0, s / 2.0),
            (1.0, 0.0),
        ] {
            assert!(close(tick(s, t), want), "t {t}: {} not {want}", tick(s, t));
        }
    }

    #[test]
    fn the_bell_turns_about_where_it_hangs() {
        let [px_, py] = ICON_PIVOTS.bell;
        assert!(
            (px_ - 0.5).abs() < 1e-6 && (py - 24.0 / 256.0).abs() < 1e-3,
            "128, 24 of 256"
        );
        for theme in &themes() {
            let m = &theme.motion;
            for size in icon_sizes(theme) {
                let Moment::Bell { hang } = Moment::bell(size) else {
                    unreachable!("a bell")
                };
                assert!(hang.y < Pixels::ZERO, "above the centre");
                for bell in [Bell::Swing, Bell::Tick] {
                    for step in 0..=60 {
                        let pose = Moment::bell(size).pose(m, bell, 0, step as f32 / 60.0);
                        // The pivot stays put: R(θ)h + T = h.
                        let (sin, cos) = pose.degrees.to_radians().sin_cos();
                        let x = hang.x * cos - hang.y * sin + pose.translate.x;
                        let y = hang.x * sin + hang.y * cos + pose.translate.y;
                        assert!((x - hang.x).as_f32().abs() < 1e-3, "{size:?} {bell:?}");
                        assert!((y - hang.y).as_f32().abs() < 1e-3, "{size:?} {bell:?}");
                    }
                }
            }
        }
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
        let bell = Moment::bell(themes()[0].size.icon_md);
        assert_eq!(bell.under_reduce(), ReducedMoment::Tint);
        assert_eq!(Moment::Check.under_reduce(), ReducedMoment::AtEnd);
        assert_eq!(Moment::Uncheck.under_reduce(), ReducedMoment::AtEnd);
    }
}
