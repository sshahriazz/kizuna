//! Loops (docs/04 §7.3 rows 38, 62, 63; §8.6 `search`, `loader`): only while their process
//! runs, never for attention. The spinner, the skeleton pulse and the search sway are SVG timed
//! transformations: GPUI moves the sprite in the scene it has, with no re-render at all (GPU).
//! The typing dots need a phase offset SVGs lack, so they run as `with_animation`, synced
//! app-wide and capped at their `max_fps`, inside the caller's small leaf view (Leaf): never put
//! them in a region view.
//!
//! Under reduce motion and with a zero period (motion zeroed) each holds still: the spinner and
//! the magnifier upright (with their text label, the caller's), the skeleton at full opacity,
//! the dots at their reduced opacity. A zero period is never divided by.

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, ElementId, IntoElement, Svg,
    TimedTransformation, Transformation, radians,
};

use crate::theme::{ActiveTheme, Motion};
use crate::tokens::TypingDots;
use crate::vendored::motion::Curve;

/// The typing indicator's dots.
pub const DOTS: usize = 3;

/// The spinner (row 63, `loader`): one clockwise turn per `duration-spin`, capped at the
/// spinner's frame rate. GPU: the view holding it never re-renders for it.
#[must_use]
pub fn spinner(icon: Svg, cx: &App) -> Svg {
    let m = &cx.theme().motion;
    let period = m.duration.spin.enter;
    if period.is_zero() || cx.reduce_motion() {
        return icon;
    }
    let turn = TimedTransformation::rotation(period, Transformation::default())
        .with_max_fps(m.loops.spinner.max_fps as f32);
    icon.with_timed_transformation(turn)
}

/// A skeleton bar's pulse (row 62): alpha there and back once per `duration-pulse`, all bars in
/// phase app-wide, `ease-settle`'s SVG easing, capped at the skeleton's frame rate. GPU.
#[must_use]
pub fn skeleton_pulse(bar: Svg, cx: &App) -> Svg {
    let m = &cx.theme().motion;
    let pulse = m.loops.skeleton;
    let period = m.duration.pulse.enter;
    let Some([from, to]) = pulse.opacity else {
        return bar;
    };
    if period.is_zero() || cx.reduce_motion() {
        return bar
            .with_transformation(Transformation::alpha(pulse.reduced_opacity.unwrap_or(from)));
    }
    let timed = TimedTransformation::new(period)
        .from(Transformation::alpha(from))
        .to(Transformation::alpha(to))
        .alternate()
        .with_easing(pulse.svg_easing.unwrap_or(m.easing.settle.svg))
        .with_max_fps(pulse.max_fps as f32);
    bar.with_timed_transformation(timed)
}

/// The magnifier's sway while a search waits (§8.6 `search`): ±`icon-sway` about its centre,
/// there and back once per `duration-loop`, `ease-settle`'s SVG easing, at the pulse cap. GPU.
/// Under reduce motion it is upright (GPUI alone would draw its tilted `from` pose).
#[must_use]
pub fn search_sway(icon: Svg, cx: &App) -> Svg {
    let m = &cx.theme().motion;
    let period = m.duration.loop_.enter;
    if period.is_zero() || cx.reduce_motion() {
        return icon;
    }
    let sway = m.icon.sway.to_radians();
    let timed = TimedTransformation::new(period)
        .from(Transformation::rotate(radians(-sway)))
        .to(Transformation::rotate(radians(sway)))
        .alternate()
        .with_easing(m.easing.settle.svg)
        .with_max_fps(m.budget.gpu_pulse_max_fps as f32);
    icon.with_timed_transformation(timed)
}

/// The typing dots (row 38): `draw` gets each dot's opacity. The wave (35 % → 100 % → 35 %,
/// each dot `stagger` behind) or, where the identity's `typing-dots` variant is `step`, one dot
/// lit at a time. Synced app-wide (`repeat_synced`) and capped (`with_max_fps`, or one render a
/// step). Call it from a small leaf view: each render re-renders that view and its parents.
pub fn typing_dots<E: IntoElement + 'static>(
    element: E,
    id: impl Into<ElementId>,
    cx: &App,
    draw: impl Fn(E, [f32; DOTS]) -> E + 'static,
) -> AnyElement {
    let theme = cx.theme();
    let m = theme.motion;
    let period = m.duration.loop_.enter;
    if period.is_zero() || cx.reduce_motion() {
        return draw(element, still_dots(&m)).into_any_element();
    }
    let animation = Animation::new(period).repeat_synced();
    match theme.variants.typing_dots {
        TypingDots::Wave => {
            let animation = animation.with_max_fps(m.loops.typing_dots.max_fps as f32);
            element
                .with_animation(id, animation, move |e, phase| draw(e, wave(&m, phase)))
                .into_any_element()
        }
        TypingDots::Step => {
            let animation = animation.with_steps(m.step.steps as usize);
            element
                .with_animation(id, animation, move |e, phase| draw(e, steps(&m, phase)))
                .into_any_element()
        }
    }
}

/// The dots held still (reduce motion, zero period).
#[must_use]
pub fn still_dots(m: &Motion) -> [f32; DOTS] {
    let dots = m.loops.typing_dots;
    [dots.reduced_opacity.unwrap_or(1.0); DOTS]
}

/// The wave at `phase` (0–1 of `duration-loop`).
#[must_use]
pub fn wave(m: &Motion, phase: f32) -> [f32; DOTS] {
    let dots = m.loops.typing_dots;
    let [low, high] = dots.opacity.unwrap_or([1.0, 1.0]);
    let period = m.duration.loop_.enter;
    if period.is_zero() {
        return still_dots(m);
    }
    let behind = dots.stagger.as_secs_f32() / period.as_secs_f32();
    let curve = Curve::of(&m.easing.settle);
    std::array::from_fn(|i| {
        let local = (phase - behind * i as f32).rem_euclid(1.0);
        let up_and_down = 1.0 - (2.0 * local - 1.0).abs();
        low + (high - low) * curve.sample(up_and_down)
    })
}

/// The stepping dots at `phase`: one lit, the others resting.
#[must_use]
pub fn steps(m: &Motion, phase: f32) -> [f32; DOTS] {
    let step = m.step;
    let count = step.steps.max(1) as f32;
    let lit = ((phase.clamp(0.0, 1.0) * count).round() as usize) % DOTS;
    std::array::from_fn(|i| if i == lit { step.lit } else { step.rest })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn the_wave_swings_between_its_opacities_with_each_dot_behind() {
        for identity in Identity::ALL {
            let m = Theme::new(identity, Variant::Light, Density::Comfortable, 1.0).motion;
            let [low, high] = m.loops.typing_dots.opacity.expect("the dots fade");
            let at_start = wave(&m, 0.0);
            assert!((at_start[0] - low).abs() < 1e-4);
            assert!((wave(&m, 0.5)[0] - high).abs() < 1e-3);
            assert!(
                at_start[1] > at_start[0],
                "the second dot is behind, on its way down"
            );
            assert_eq!(steps(&m, 0.0), [m.step.lit, m.step.rest, m.step.rest]);
            assert_eq!(steps(&m, 1.0 / 3.0)[1], m.step.lit);
        }
    }

    #[test]
    fn a_zero_period_holds_the_dots_still() {
        let m = Theme::new(Identity::ALL[0], Variant::Light, Density::Comfortable, 1.0)
            .motion
            .zeroed();
        let still = still_dots(&m);
        assert_eq!(wave(&m, 0.3), still);
        assert_eq!(
            still,
            [m.loops.typing_dots.reduced_opacity.expect("held"); DOTS]
        );
    }
}
