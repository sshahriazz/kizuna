//! The reaction burst (docs/04 §7.3 row 54): when you add a reaction, a ring of dots in
//! `accent-solid` grows and fades out around the emoji, with the identity's radii, scales and
//! alpha (its part's §7), over `duration-burst` with `ease-enter`, at up to 60 fps. Drawn
//! above the chip and outside its bounds, with no hit area, in its own leaf view so only it
//! redraws each frame (Leaf cost). Plays once, only for your own add; never under reduce
//! motion (don't mount it then).
//!
//! The row asks for "one monochrome SVG"; the dots are drawn as round boxes instead, the same
//! picture with no asset, until GPUI has one-shot timed transformations (§7.5). Each dot is
//! `size-dot` (the unread dot's size) at the frame's scale.

use std::f32::consts::TAU;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};

use crate::ActiveTheme as _;
use crate::motion::Transition;
use crate::motion::choreography::{burst, burst_frame};
use crate::registry::{Component, Scope, Status};
use crate::traits::Clickable as _;

/// The burst around one emoji. Make it with [`burst_view`].
pub struct Burst {
    /// 0 → 1 over the burst; the caller's ([`super::ReactionMotion`]).
    progress: Transition<f32>,
}

/// The burst's leaf view, kept by `id` in the view rendering now, driven by `progress` (the
/// caller restarts it at 0 when you add a reaction). Place it at the emoji's centre.
pub fn burst_view(
    id: impl Into<ElementId>,
    progress: &Transition<f32>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Burst> {
    let progress = progress.clone();
    let made = progress.clone();
    let view = window.use_keyed_state(id, cx, move |_, _| Burst { progress: made });
    view.update(cx, |b, _| b.progress = progress);
    view
}

impl Render for Burst {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let m = &theme.motion;
        let sample = self.progress.sample(1.0, &burst(m), window, cx);
        // Nothing once it has ended (and nothing before it was ever started).
        if sample.value >= 1.0 || cx.reduce_motion() {
            return div().into_any_element();
        }
        let frame = burst_frame(m, sample.value);
        let dot = theme.size.dot * frame.scale;
        let count = m.burst.dots.max(1);
        let dots = (0..count).map(|i| {
            let angle = TAU * i as f32 / count as f32;
            let (x, y) = (frame.radius * angle.cos(), frame.radius * angle.sin());
            div()
                .absolute()
                .left(x - dot / 2.)
                .top(y - dot / 2.)
                .size(dot)
                .rounded_full()
                .bg(theme.colors.accent_solid)
        });
        // A point at the emoji's centre; the dots sit around it, outside the chip.
        div()
            .absolute()
            .size_0()
            .opacity(frame.alpha)
            .children(dots)
            .into_any_element()
    }
}

impl Component for Burst {
    const NAME: &'static str = "Reaction burst";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The ring of dots that grows and fades around an emoji \
        when you add a reaction: once, never for others' reactions or under reduce motion.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let progress = window
            .use_keyed_state("burst-preview", cx, |_, _| Transition::from(0.0))
            .read(cx)
            .clone();
        let replay = progress.clone();
        let side = theme.size.emoji_reaction;
        let burst = burst_view("burst-preview-view", &progress, window, cx);
        div()
            .flex()
            .items_center()
            .gap(theme.space.s8)
            .p(theme.space.s8)
            .child(
                div()
                    .relative()
                    .size(side)
                    .child(super::emoji_still(
                        "\u{1f389}",
                        super::EmojiSize::Reaction,
                        window,
                        cx,
                    ))
                    .child(div().absolute().top(side / 2.).left(side / 2.).child(burst)),
            )
            .child(
                crate::button::button("burst-preview-play", "Play").on_click(move |_, _, cx| {
                    replay.jump_to(0.0);
                    cx.refresh_windows();
                }),
            )
            .into_any_element()
    }
}
