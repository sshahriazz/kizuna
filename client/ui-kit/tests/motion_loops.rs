//! Loops cost no full-view re-render (docs/04 §7.4, §8.7): the SVG loops (spinner, skeleton
//! pulse, search sway) never re-render the view that holds them; the typing dots re-render only
//! their own small leaf and its thin parent, at most their frame cap (the wave) or once a step
//! (Sumi's step variant), while a cached sibling region is reused. Under reduce motion and
//! zeroed motion nothing loops. Render counts in a headless window; every loop's period is
//! checked to be non-zero first, so a still loop can't pass for a cheap one.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, StyleRefinement,
    Styled as _, TestAppContext, Window, WindowHandle, div, px, red, svg,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::motion::loops;
use kizuna_ui_kit::theme::{self, Preferences};
use kizuna_ui_kit::tokens::{Identity, TypingDots};

const SQUARE: &[u8] =
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="8" height="16"/></svg>"#;

type Count = Rc<Cell<usize>>;

fn bump(count: &Count) {
    count.set(count.get() + 1);
}

/// A view holding the three SVG loops.
struct Spinners {
    renders: Count,
}

impl Render for Spinners {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        let icon = || svg().data(SQUARE).size(px(16.)).text_color(red());
        div()
            .child(loops::spinner(icon(), cx))
            .child(loops::skeleton_pulse(icon(), cx))
            .child(loops::search_sway(icon(), cx))
    }
}

/// A region the loop must not touch.
struct Region {
    renders: Count,
}

impl Render for Region {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        div().size_full()
    }
}

/// The typing dots' small leaf view.
struct Dots {
    renders: Count,
}

impl Render for Dots {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        loops::typing_dots(div().flex(), "typing-dots", cx, |row, opacities| {
            row.children(opacities.map(|o| div().size(px(4.)).bg(red()).opacity(o)))
        })
    }
}

/// A thin parent: a cached region beside the dots' leaf.
struct Pane {
    region: Entity<Region>,
    dots: Entity<Dots>,
    renders: Count,
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bump(&self.renders);
        div()
            .size(px(200.))
            .child(
                self.region
                    .clone()
                    .cached(StyleRefinement::default().size(px(100.))),
            )
            .child(self.dots.clone())
    }
}

fn init(cx: &mut TestAppContext) {
    init_as(cx, None);
}

fn init_as(cx: &mut TestAppContext, identity: Option<Identity>) {
    let preferences = Preferences {
        identity,
        ..Preferences::default()
    };
    cx.update(|cx| kizuna_ui_kit::init(preferences, cx));
    cx.update(|cx| {
        let d = &cx.theme().motion.duration;
        for (name, period) in [
            ("duration-spin", d.spin.enter),
            ("duration-pulse", d.pulse.enter),
            ("duration-loop", d.loop_.enter),
        ] {
            assert!(!period.is_zero(), "{name} is zero: the loop would be still");
        }
    });
}

/// The renders of each view in the pane.
struct Counts {
    region: Count,
    pane: Count,
    dots: Count,
}

impl Counts {
    fn now(&self) -> [usize; 3] {
        [self.region.get(), self.pane.get(), self.dots.get()]
    }
}

/// `frames` frames `ms` apart: clock, frame callbacks, renders.
fn run<V: Render + 'static>(
    window: &WindowHandle<V>,
    cx: &mut TestAppContext,
    frames: usize,
    ms: u64,
) {
    for _ in 0..frames {
        cx.executor().advance_clock(Duration::from_millis(ms));
        window
            .update(cx, |_, window, cx| window.simulate_next_frame(cx))
            .expect("the window is open");
        cx.run_until_parked();
    }
}

#[gpui::test]
fn svg_loops_never_re_render_their_view(cx: &mut TestAppContext) {
    init(cx);
    let renders = Count::default();
    let window = cx.add_window({
        let renders = renders.clone();
        move |_, _| Spinners { renders }
    });
    cx.run_until_parked();
    let first = renders.get();
    run(&window, cx, 60, 16);
    assert_eq!(
        renders.get(),
        first,
        "a second of spinning, pulsing and swaying: no render"
    );
}

/// Opens the pane; returns its render counts.
fn pane(cx: &mut TestAppContext) -> (WindowHandle<Pane>, Counts) {
    let counts = Counts {
        region: Count::default(),
        pane: Count::default(),
        dots: Count::default(),
    };
    let region = cx.new({
        let renders = counts.region.clone();
        |_| Region { renders }
    });
    let dots = cx.new({
        let renders = counts.dots.clone();
        |_| Dots { renders }
    });
    let renders = counts.pane.clone();
    let window = cx.add_window(move |_, _| Pane {
        region,
        dots,
        renders,
    });
    cx.run_until_parked();
    (window, counts)
}

/// A second, as 125 frames 8 ms apart.
const FRAMES: usize = 125;
const FRAME_MS: u64 = 8;
const SECOND: Duration = Duration::from_millis(FRAMES as u64 * FRAME_MS);

/// One second of typing dots at 125 Hz: the dots' and the pane's renders in it (equal: the
/// thin parent re-renders with its leaf, nothing more), the cached region never.
fn one_second_of_dots(cx: &mut TestAppContext) -> usize {
    let (window, counts) = pane(cx);
    let [region, pane, dots] = counts.now();
    run(&window, cx, FRAMES, FRAME_MS);
    let [region_after, pane_after, dots_after] = counts.now();
    let ticks = dots_after - dots;
    assert!(ticks > 0, "the dots move");
    assert_eq!(
        pane_after - pane,
        ticks,
        "the parent renders only with its leaf"
    );
    assert_eq!(
        region_after, region,
        "the cached region is never re-rendered"
    );
    ticks
}

#[gpui::test]
fn typing_dots_re_render_only_their_leaf_within_their_cap(cx: &mut TestAppContext) {
    init(cx);
    let (variant, cap) = cx.update(|cx| {
        let theme = cx.theme();
        (
            theme.variants.typing_dots,
            theme.motion.loops.typing_dots.max_fps,
        )
    });
    assert_eq!(
        variant,
        TypingDots::Wave,
        "the default identity's dots wave"
    );
    let ticks = one_second_of_dots(cx);
    assert!(
        ticks as u32 <= cap + 1,
        "{ticks} renders in a second; capped at {cap}"
    );
}

#[gpui::test]
fn sumis_stepping_dots_render_once_a_step(cx: &mut TestAppContext) {
    init_as(cx, Some(Identity::Sumi));
    let (variant, period, steps) = cx.update(|cx| {
        let theme = cx.theme();
        let m = &theme.motion;
        (
            theme.variants.typing_dots,
            m.duration.loop_.enter,
            m.step.steps,
        )
    });
    assert_eq!(variant, TypingDots::Step, "Sumi's dots step");
    let step = period / steps;
    let expected = SECOND.as_secs_f32() / step.as_secs_f32();
    let ticks = one_second_of_dots(cx);
    assert!(
        (ticks as f32 - expected).abs() <= 1.0,
        "{ticks} renders in a second; a step every {step:?} is {expected:.1}"
    );
}

#[gpui::test]
fn reduce_motion_and_zeroed_motion_stop_every_loop(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let (window, counts) = pane(cx);
    let dots = counts.dots;
    let before = dots.get();
    run(&window, cx, 30, 16);
    assert_eq!(dots.get(), before, "reduced: the dots hold still");

    cx.update(|cx| {
        cx.set_reduce_motion(false);
        theme::set_motion_zeroed(true, cx);
    });
    cx.run_until_parked();
    let before = dots.get();
    run(&window, cx, 30, 16);
    assert_eq!(dots.get(), before, "zeroed: a zero period is a still loop");
}
