//! The segmented plate and the tab bar moving to a new choice (docs/04 §7.3 row 44): a
//! `spring-snug` in units of options, kept beside the control by its id. Counting in options,
//! not pixels, means only a new choice moves it: an identity, density or text-size change
//! resizes the options and the plate or bar follows at once (§7.1 rule 1). A second choice
//! while it moves retargets the spring, which keeps its place and speed (rule 6). Under reduce
//! motion, and with motion zeroed, it is at the choice at once.

use std::sync::Arc;

use gpui::{App, Bounds, ElementId, Entity, Pixels, SharedString, Window};

use crate::ActiveTheme as _;
use crate::motion::Spring;
use crate::motion::choreography::{self, Sprung};

/// A control's glide, and where its options were last drawn (the tab bar's spans).
pub(super) struct Glide {
    spring: Spring,
    /// Each option's left edge from the first option's, and its width, as last drawn.
    spans: Vec<(Pixels, Pixels)>,
}

/// The glide of the control with element `id`.
pub(super) fn glide(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Glide> {
    let key = ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static("glide"));
    window.use_keyed_state(key, cx, |_, _| Glide {
        spring: Spring::new(),
        spans: Vec::new(),
    })
}

/// Where the glide stands now, in options (0 is the first), on its way to `target` (one
/// option is about `unit` wide: the spring's tolerance is a quarter pixel of it). It asks the
/// view being drawn for frames while it moves.
pub(super) fn position(
    glide: &Entity<Glide>,
    target: usize,
    unit: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let mut policy = choreography::sprung(&cx.theme().motion, Sprung::Underline);
    policy.epsilon /= unit.as_f32().max(f32::EPSILON);
    let spring = glide.read(cx).spring.clone();
    let goal = target as f32;
    spring.sample(goal, &policy, window, cx)
}

/// Whether a glide at `position` is still on its way to `target` (drawn between options).
pub(super) fn moving(position: f32, target: usize) -> bool {
    (position - target as f32).abs() > f32::EPSILON
}

/// Keeps where the options were drawn: each one's left edge from the first's, and its width.
pub(super) fn keep_spans(glide: &Entity<Glide>, bounds: &[Bounds<Pixels>], cx: &mut App) {
    let first = bounds.first().map_or(Pixels::ZERO, |b| b.origin.x);
    let spans = bounds
        .iter()
        .map(|b| (b.origin.x - first, b.size.width))
        .collect();
    glide.update(cx, |glide, _| glide.spans = spans);
}

/// The spans last drawn.
pub(super) fn spans(glide: &Entity<Glide>, cx: &App) -> Vec<(Pixels, Pixels)> {
    glide.read(cx).spans.clone()
}

/// The span between the options either side of `position` (in options), mixed by how far it
/// is from one to the next: a tab bar on its way, moving and fitting its width as it goes.
/// `None` until every option has been drawn once.
#[must_use]
pub(super) fn between(
    spans: &[(Pixels, Pixels)],
    position: f32,
    count: usize,
) -> Option<(Pixels, Pixels)> {
    if spans.len() != count || count == 0 {
        return None;
    }
    let last = (count - 1) as f32;
    let at = position.clamp(0.0, last);
    let from = at.floor();
    let t = at - from;
    let i = from as usize;
    let (left, width) = *spans.get(i)?;
    let (next_left, next_width) = *spans.get((i + 1).min(count - 1))?;
    Some((
        left + (next_left - left) * t,
        width + (next_width - width) * t,
    ))
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    #[test]
    fn the_bar_moves_and_fits_its_width_between_two_tabs() {
        let spans = [(px(0.), px(60.)), (px(64.), px(100.)), (px(168.), px(40.))];
        assert_eq!(between(&spans, 0.0, 3), Some((px(0.), px(60.))));
        assert_eq!(between(&spans, 1.0, 3), Some((px(64.), px(100.))));
        assert_eq!(between(&spans, 1.5, 3), Some((px(116.), px(70.))));
        assert_eq!(between(&spans, 2.0, 3), Some((px(168.), px(40.))));
        assert_eq!(
            between(&spans, 2.1, 3),
            Some((px(168.), px(40.))),
            "an overshoot stays on the last tab"
        );
        assert_eq!(between(&spans, 0.5, 4), None, "not every tab drawn yet");
        assert!(moving(1.5, 2) && !moving(2.0, 2));
    }
}
