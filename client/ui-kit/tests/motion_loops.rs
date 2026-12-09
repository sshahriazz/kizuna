//! Loops cost no full-view re-render (docs/04 §7.4, §8.7): the SVG loops (spinner, skeleton
//! pulse, search sway) never re-render the view that holds them; the typing dots re-render only
//! their own small leaf, at most their frame cap, while a cached sibling region is reused.
//! Under reduce motion and zeroed motion nothing loops. Render counts in a headless window.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, StyleRefinement,
    Styled as _, TestAppContext, Window, WindowHandle, div, px, red, svg,
};
use kizuna_ui_kit::motion::loops;
use kizuna_ui_kit::theme::{self, Preferences};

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
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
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
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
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

/// Opens the pane; returns the region's and the dots' render counts.
fn pane(cx: &mut TestAppContext) -> (WindowHandle<Pane>, Count, Count) {
    let region_renders = Count::default();
    let dot_renders = Count::default();
    let region = cx.new({
        let renders = region_renders.clone();
        |_| Region { renders }
    });
    let dots = cx.new({
        let renders = dot_renders.clone();
        |_| Dots { renders }
    });
    let window = cx.add_window(move |_, _| Pane { region, dots });
    cx.run_until_parked();
    (window, region_renders, dot_renders)
}

#[gpui::test]
fn typing_dots_re_render_only_their_leaf_within_their_cap(cx: &mut TestAppContext) {
    init(cx);
    let (window, region, dots) = pane(cx);
    let (region_before, dots_before) = (region.get(), dots.get());
    // One second at 120 Hz.
    run(&window, cx, 120, 8);
    let ticks = dots.get() - dots_before;
    let cap = cx.update(|cx| {
        use kizuna_ui_kit::ActiveTheme as _;
        let m = &cx.theme().motion;
        m.loops.typing_dots.max_fps.max(m.step.steps * 2)
    });
    assert!(ticks > 0, "the dots move");
    assert!(
        ticks as u32 <= cap + 1,
        "{ticks} renders in a second; capped at {cap}"
    );
    assert_eq!(
        region.get(),
        region_before,
        "the cached region is never re-rendered"
    );
}

#[gpui::test]
fn reduce_motion_and_zeroed_motion_stop_every_loop(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let (window, _, dots) = pane(cx);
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
