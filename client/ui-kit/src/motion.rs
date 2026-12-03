//! Motion tokens (§7): durations, easing curves and springs.
//!
//! GPUI renders end states when the OS asks to reduce motion, so views using
//! these tokens through `with_animation` / `with_spring` respect it for free.

use std::time::Duration;

use gpui::SpringConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DurationToken {
    pub name: &'static str,
    pub duration: Duration,
    pub usage: &'static str,
}

pub const INSTANT: Duration = Duration::from_millis(80);
pub const FAST: Duration = Duration::from_millis(120);
pub const BASE: Duration = Duration::from_millis(180);
pub const MODERATE: Duration = Duration::from_millis(240);
pub const SLOW: Duration = Duration::from_millis(320);
pub const DELIBERATE: Duration = Duration::from_millis(420);
pub const LOOP: Duration = Duration::from_millis(1200);

pub const DURATIONS: &[DurationToken] = &[
    DurationToken {
        name: "duration-instant",
        duration: INSTANT,
        usage: "Hover/pressed colour, tooltip fade, focus glow.",
    },
    DurationToken {
        name: "duration-fast",
        duration: FAST,
        usage: "Menus and popovers in, new-message fade, unread count roll.",
    },
    DurationToken {
        name: "duration-base",
        duration: BASE,
        usage: "Toasts, banners, selection changes, message send confirm.",
    },
    DurationToken {
        name: "duration-moderate",
        duration: MODERATE,
        usage: "Panels and modals in, theme cross-fade, presence colour change.",
    },
    DurationToken {
        name: "duration-slow",
        duration: SLOW,
        usage: "Workspace switch (shared-axis), large layout changes.",
    },
    DurationToken {
        name: "duration-deliberate",
        duration: DELIBERATE,
        usage: "Onboarding and empty-state illustrations only.",
    },
    DurationToken {
        name: "duration-loop",
        duration: LOOP,
        usage: "Typing dots and skeleton shimmer (synced app-wide, 60 fps max).",
    },
];

/// Exits run at about 75 % of the matching entrance ("fast in, gentle out").
#[must_use]
pub fn exit_duration(enter: Duration) -> Duration {
    enter.mul_f32(0.75)
}

/// A CSS-style `cubic-bezier(x1, y1, x2, y2)` easing curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    /// Eased progress for linear progress `t` in 0..=1.
    #[must_use]
    pub fn at(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if t == 0.0 || t == 1.0 {
            return t;
        }
        let curve = |a: f32, b: f32, u: f32| {
            let v = 1.0 - u;
            3.0 * v * v * u * a + 3.0 * v * u * u * b + u * u * u
        };
        // x(u) is monotonic for x1, x2 in 0..=1: bisect for the u where x(u) = t.
        let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
        let mut u = t;
        for _ in 0..32 {
            let x = curve(self.x1, self.x2, u);
            if (x - t).abs() < 1e-5 {
                break;
            }
            if x < t {
                lo = u;
            } else {
                hi = u;
            }
            u = (lo + hi) / 2.0;
        }
        curve(self.y1, self.y2, u)
    }

    /// The curve as a GPUI easing function.
    pub fn easing(self) -> impl Fn(f32) -> f32 + 'static {
        move |t| self.at(t)
    }
}

pub const EASE_STANDARD: CubicBezier = CubicBezier {
    x1: 0.2,
    y1: 0.0,
    x2: 0.0,
    y2: 1.0,
};
pub const EASE_ENTER: CubicBezier = CubicBezier {
    x1: 0.05,
    y1: 0.7,
    x2: 0.1,
    y2: 1.0,
};
pub const EASE_EXIT: CubicBezier = CubicBezier {
    x1: 0.3,
    y1: 0.0,
    x2: 0.8,
    y2: 0.15,
};
pub const EASE_LINEAR: CubicBezier = CubicBezier {
    x1: 0.0,
    y1: 0.0,
    x2: 1.0,
    y2: 1.0,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EasingToken {
    pub name: &'static str,
    pub curve: CubicBezier,
    pub usage: &'static str,
}

pub const EASINGS: &[EasingToken] = &[
    EasingToken {
        name: "ease-standard",
        curve: EASE_STANDARD,
        usage: "Default for state changes that stay on screen (colour, size, position).",
    },
    EasingToken {
        name: "ease-enter",
        curve: EASE_ENTER,
        usage: "Emphasized decelerate: things arriving (panels, toasts, menus, new messages).",
    },
    EasingToken {
        name: "ease-exit",
        curve: EASE_EXIT,
        usage: "Emphasized accelerate: things leaving (dismissed toasts, closed menus).",
    },
    EasingToken {
        name: "ease-linear",
        curve: EASE_LINEAR,
        usage: "Progress, shimmer and loops only.",
    },
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringToken {
    pub name: &'static str,
    pub config: SpringConfig,
    pub usage: &'static str,
}

pub const SPRING_SNAPPY: SpringConfig = SpringConfig::new(500.0, 40.0, 1.0);
pub const SPRING_GENTLE: SpringConfig = SpringConfig::new(220.0, 26.0, 1.0);
pub const SPRING_BOUNCY: SpringConfig = SpringConfig::new(400.0, 18.0, 1.0);

/// When the app's shared loop clock started.
struct LoopEpoch(std::time::Instant);

impl gpui::Global for LoopEpoch {}

/// How far a looping animation (a spinner turn, a skeleton shimmer) is
/// through its `period`, from 0.0 up to 1.0, on one clock shared by the
/// whole app, so every loop on screen moves in step. Asks for the next
/// frame. Under reduce motion it is always 0.0 (the loop's still start)
/// and asks for nothing.
pub fn loop_phase(period: Duration, window: &mut gpui::Window, cx: &mut gpui::App) -> f32 {
    match phase_now(period, cx) {
        Some(phase) => {
            window.request_animation_frame();
            phase
        }
        None => 0.0,
    }
}

/// The shared loop clock's phase now; `None` under reduce motion.
fn phase_now(period: Duration, cx: &mut gpui::App) -> Option<f32> {
    if cx.reduce_motion() || period.is_zero() {
        return None;
    }
    let now = cx.background_executor().now();
    if !cx.has_global::<LoopEpoch>() {
        cx.set_global(LoopEpoch(now));
    }
    let elapsed = now.saturating_duration_since(cx.global::<LoopEpoch>().0);
    Some((elapsed.as_secs_f64() % period.as_secs_f64() / period.as_secs_f64()) as f32)
}

/// How many times `value` has changed since the element keyed `key` first
/// showed it (0: never). Key a transition's animation with it, so a control
/// animates when its value changes but not when it first appears.
pub fn changes<T: PartialEq + Clone + 'static>(
    key: impl Into<gpui::ElementId>,
    value: &T,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> usize {
    let state = window.use_keyed_state(key, cx, |_, _| (value.clone(), 0usize));
    let (last, count) = state.read(cx).clone();
    if last == *value {
        return count;
    }
    state.update(cx, |s, _| *s = (value.clone(), count + 1));
    count + 1
}

/// A spring as a duration and easing curve, for `with_animation` (an
/// element that appears once rather than following a changing target).
#[must_use]
pub fn spring_curve(config: SpringConfig) -> gpui::Animation {
    let (duration, easing) = gpui::sampled_easing(config, 0.001);
    gpui::Animation::new(duration).with_easing(easing)
}

/// How high a [`hop`] lifts, in pixels.
pub const HOP_LIFT: f32 = 4.0;

/// `child` jumps up and settles, on the bouncy spring: celebration-scale
/// feedback only (a reaction you just added, an unread count going up). It
/// moves with `top`, so nothing around it shifts. `occurrence` names this
/// hop: 0 is "none" (the child sits still), and each new value plays it once.
/// Under reduce motion the child never moves.
pub fn hop(
    id: impl Into<gpui::ElementId>,
    occurrence: usize,
    child: impl gpui::IntoElement,
) -> impl gpui::IntoElement {
    use gpui::{AnimationExt as _, ParentElement as _, Styled as _, prelude::FluentBuilder as _};
    let id: gpui::ElementId = id.into();
    let key = gpui::ElementId::NamedInteger(format!("{id}-hop").into(), occurrence as u64);
    gpui::div().relative().child(child).with_animation(
        key,
        spring_curve(SPRING_BOUNCY),
        move |d, t| {
            // A spring runs 0 → 1 with overshoot; the lift is how far it is
            // from rest, so it rises at once and settles with a bounce.
            let lift = if occurrence == 0 {
                0.0
            } else {
                HOP_LIFT * (1.0 - t)
            };
            d.when(lift != 0.0, |d| d.top(gpui::px(-lift)))
        },
    )
}

/// [`hop`] each time `value` changes after the element keyed `id` first
/// showed it (an unread count, a reaction's count changed by someone else).
pub fn hop_on_change<T: PartialEq + Clone + 'static>(
    id: impl Into<gpui::ElementId>,
    value: &T,
    child: impl gpui::IntoElement,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> impl gpui::IntoElement {
    let id: gpui::ElementId = id.into();
    let n = changes(
        gpui::ElementId::NamedChild(std::sync::Arc::new(id.clone()), "hop".into()),
        value,
        window,
        cx,
    );
    hop(id, n, child)
}

pub const SPRINGS: &[SpringToken] = &[
    SpringToken {
        name: "spring-snappy",
        config: SPRING_SNAPPY,
        usage: "Toggles, small controls, focus moves, list selection. Damping ratio 0.89.",
    },
    SpringToken {
        name: "spring-gentle",
        config: SPRING_GENTLE,
        usage: "Panels, sidebar collapse, drag reorder, banners. Damping ratio 0.88.",
    },
    SpringToken {
        name: "spring-bouncy",
        config: SPRING_BOUNCY,
        usage: "Celebration-scale feedback only: reaction pop, unread pill appear, emoji picker select. Damping ratio 0.45.",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_and_end_in_place_and_never_go_backwards() {
        for token in EASINGS {
            let c = token.curve;
            assert_eq!((c.at(0.0), c.at(1.0)), (0.0, 1.0), "{}", token.name);
            let mut last = 0.0;
            for i in 1..=100 {
                let y = c.at(i as f32 / 100.0);
                assert!(y + 1e-4 >= last, "{} goes backwards at {i}", token.name);
                last = y;
            }
        }
        // Enter is front-loaded, exit is back-loaded, linear is linear.
        assert!(EASE_ENTER.at(0.25) > 0.6);
        assert!(EASE_EXIT.at(0.5) < 0.2);
        assert!((EASE_LINEAR.at(0.3) - 0.3).abs() < 1e-3);
    }

    #[gpui::test]
    fn loops_share_one_clock_and_stop_under_reduce_motion(cx: &mut gpui::TestAppContext) {
        let phase =
            |cx: &mut gpui::TestAppContext| cx.update(|cx| phase_now(LOOP, cx).unwrap_or(0.0));
        let start = phase(cx);
        cx.executor().advance_clock(LOOP / 4);
        let later = phase(cx);
        assert!(
            (later - start - 0.25).abs() < 1e-3,
            "a quarter period later: {start} → {later}"
        );
        cx.executor().advance_clock(LOOP * 3 / 4);
        assert!((phase(cx) - start).abs() < 1e-3, "it loops");
        cx.update(|cx| cx.set_reduce_motion(true));
        cx.executor().advance_clock(LOOP / 3);
        assert_eq!(phase(cx), 0.0, "still under reduce motion");
    }

    #[test]
    fn springs_have_the_documented_damping() {
        let ratio = |c: SpringConfig| c.canonical().1;
        assert!((ratio(SPRING_SNAPPY) - 0.89).abs() < 0.01);
        assert!((ratio(SPRING_GENTLE) - 0.88).abs() < 0.01);
        assert!((ratio(SPRING_BOUNCY) - 0.45).abs() < 0.01);
        assert_eq!(exit_duration(MODERATE), Duration::from_millis(180));
    }
}
