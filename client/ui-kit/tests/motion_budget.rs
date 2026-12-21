//! The cost budget in a headless GPUI window (docs/04 §7.3, §7.4): bookings are by owner, so a
//! pane toggled open, shut and open again keeps its one pane slot and a spring retargeted
//! mid-flight books until its new settle; a pane's content and the banner's text ride on their
//! surface's booking, so rows 1, 2 and 14 play whole. Frames are delivered by hand.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Context, IntoElement, Render, Styled as _, TestAppContext, Window, WindowHandle, div, px,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::motion::choreography::{self, Sprung};
use kizuna_ui_kit::motion::{Cost, Phase, Presence, PresenceSample, Spring, budget};
use kizuna_ui_kit::theme::Preferences;

const WIDTH: f32 = 200.0;
const TRAVEL: f32 = 20.0;

/// A surface on a spring with content on a presence: a pane beside the main pane, or the
/// connection banner and its text.
struct Pane {
    open: bool,
    banner: bool,
    surface: Spring,
    content: Presence,
    seen: Rc<RefCell<Vec<(f32, PresenceSample)>>>,
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = cx.theme().motion;
        let row = if self.open {
            Sprung::PaneOpen
        } else {
            Sprung::PaneClose
        };
        let target = if self.open { WIDTH } else { 0.0 };
        let width: f32 = self
            .surface
            .sample(target, &choreography::sprung(&m, row), window, cx);
        let content = if self.banner {
            choreography::banner_text(&m)
        } else {
            choreography::pane_content(&m)
        };
        let sample = self
            .content
            .sample(self.open, &content.presence, window, cx);
        self.seen.borrow_mut().push((width, sample));
        div().w(px(width))
    }
}

/// Two switch knobs, each a region-class spring.
struct Knobs {
    on: [bool; 2],
    springs: [Spring; 2],
    seen: Rc<RefCell<Vec<[f32; 2]>>>,
}

impl Render for Knobs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let policy = choreography::sprung(&cx.theme().motion, Sprung::SwitchKnob);
        let mut at = [0.0; 2];
        for (i, spring) in self.springs.iter().enumerate() {
            let target = if self.on[i] { TRAVEL } else { 0.0 };
            at[i] = spring.sample(target, &policy, window, cx);
        }
        self.seen.borrow_mut().push(at);
        div().size(px(40.))
    }
}

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
}

fn frame<V: Render + 'static>(window: &WindowHandle<V>, cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    window
        .update(cx, |_, window, cx| window.simulate_next_frame(cx))
        .expect("the window is open");
    cx.run_until_parked();
}

fn set<V: Render + 'static>(
    window: &WindowHandle<V>,
    cx: &mut TestAppContext,
    f: impl FnOnce(&mut V),
) {
    window
        .update(cx, |view, _, cx| {
            f(view);
            cx.notify();
        })
        .expect("the window is open");
    cx.run_until_parked();
}

fn regions<V: Render + 'static>(window: &WindowHandle<V>, cx: &mut TestAppContext) -> usize {
    booked(Cost::Region, window, cx)
}

/// Pane springs book their own class (docs/04 §7.3): never waiting for a Region.
fn panes<V: Render + 'static>(window: &WindowHandle<V>, cx: &mut TestAppContext) -> usize {
    booked(Cost::Pane, window, cx)
}

fn booked<V: Render + 'static>(
    cost: Cost,
    window: &WindowHandle<V>,
    cx: &mut TestAppContext,
) -> usize {
    window
        .update(cx, |_, window, cx| budget::running(cost, window, cx))
        .expect("the window is open")
}

type PaneSeen = Rc<RefCell<Vec<(f32, PresenceSample)>>>;

fn pane(cx: &mut TestAppContext, banner: bool) -> (WindowHandle<Pane>, PaneSeen) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let window = cx.add_window({
        let seen = seen.clone();
        move |_, _| Pane {
            open: false,
            banner,
            surface: Spring::new(),
            content: Presence::new(),
            seen,
        }
    });
    cx.run_until_parked();
    (window, seen)
}

fn last(seen: &PaneSeen) -> (f32, PresenceSample) {
    *seen.borrow().last().expect("rendered")
}

/// Frames until the content is part-way in, with the surface still moving; `false` if that
/// never happens (one of them was refused and jumped).
fn until_both_move(window: &WindowHandle<Pane>, seen: &PaneSeen, cx: &mut TestAppContext) -> bool {
    for _ in 0..40 {
        frame(window, cx, 16);
        let (width, content) = last(seen);
        let opacity = content.opacity();
        if opacity > 0.0 && opacity < 1.0 {
            return width > 0.0 && width < WIDTH;
        }
    }
    false
}

#[gpui::test]
fn a_pane_opens_with_its_surface_and_its_content_both_moving(cx: &mut TestAppContext) {
    init(cx);
    let (window, seen) = pane(cx, false);
    set(&window, cx, |p| p.open = true);
    let (width, content) = last(&seen);
    assert!(width < WIDTH, "the surface springs open");
    assert_eq!(
        content.phase,
        Phase::Entering,
        "the content waits for delay-content"
    );
    assert!(
        until_both_move(&window, &seen, cx),
        "row 1: the content fades in while the surface opens"
    );
    assert_eq!(panes(&window, cx), 1, "one pane booking");
    assert_eq!(regions(&window, cx), 0, "and no region");
}

#[gpui::test]
fn a_pane_closed_during_its_content_fade_plays_its_close(cx: &mut TestAppContext) {
    init(cx);
    let (window, seen) = pane(cx, false);
    set(&window, cx, |p| p.open = true);
    assert!(until_both_move(&window, &seen, cx));

    set(&window, cx, |p| p.open = false);
    let (width, content) = last(&seen);
    assert_eq!(
        content.phase,
        Phase::Exiting,
        "row 2: the content fades out"
    );
    assert!(width > 0.0, "the surface was not refused: {width}");
    frame(&window, cx, 16);
    frame(&window, cx, 16);
    let (closing, content) = last(&seen);
    assert!(closing > 0.0, "still closing, not jumped shut: {closing}");
    assert_ne!(content.phase, Phase::Absent, "still fading out");
    assert_eq!(panes(&window, cx), 1, "one booking for the pane, not two");

    // And open again mid-close: the same owner, the same slot.
    set(&window, cx, |p| p.open = true);
    let (reopening, content) = last(&seen);
    assert!(reopening > 0.0 && reopening < WIDTH, "moving: {reopening}");
    assert_eq!(content.phase, Phase::Entering);
    assert_eq!(panes(&window, cx), 1);
}

#[gpui::test]
fn the_banner_grows_and_its_text_fades_in_after(cx: &mut TestAppContext) {
    init(cx);
    let (window, seen) = pane(cx, true);
    set(&window, cx, |p| p.open = true);
    assert!(
        until_both_move(&window, &seen, cx),
        "row 14: the banner's spring and its text both play"
    );
}

#[gpui::test]
fn under_reduce_motion_the_banner_text_goes_at_once(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let (window, seen) = pane(cx, true);
    set(&window, cx, |p| p.open = true);
    for _ in 0..20 {
        frame(&window, cx, 16);
    }
    assert_eq!(last(&seen).1.phase, Phase::Present);
    set(&window, cx, |p| p.open = false);
    assert_eq!(last(&seen).1.phase, Phase::Absent, "going is instant");

    let (window, seen) = pane(cx, false);
    set(&window, cx, |p| p.open = true);
    for _ in 0..20 {
        frame(&window, cx, 16);
    }
    set(&window, cx, |p| p.open = false);
    assert_eq!(
        last(&seen).1.phase,
        Phase::Exiting,
        "a pane's content: the reduced fade"
    );
}

/// How long a knob takes to settle from 0 to `TRAVEL` with no retarget.
fn settle_time(cx: &mut TestAppContext) -> Duration {
    let policy = cx.update(|cx| choreography::sprung(&cx.theme().motion, Sprung::SwitchKnob));
    let t0 = Instant::now();
    let probe = Spring::new();
    probe.sample_at(0.0, &policy, t0, false);
    (0..5000)
        .map(Duration::from_millis)
        .find(|d| !probe.sample_at(TRAVEL, &policy, t0 + *d, false).moving)
        .expect("it settles")
}

#[gpui::test]
fn a_retargeted_spring_keeps_its_slot_until_its_new_settle(cx: &mut TestAppContext) {
    init(cx);
    let first_settle = settle_time(cx);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let window = cx.add_window({
        let seen = seen.clone();
        move |_, _| Knobs {
            on: [false; 2],
            springs: [Spring::new(), Spring::new()],
            seen,
        }
    });
    cx.run_until_parked();

    set(&window, cx, |k| k.on[0] = true);
    let mut elapsed = Duration::ZERO;
    for _ in 0..10 {
        frame(&window, cx, 16);
        elapsed += Duration::from_millis(16);
    }
    // Toggled back: it re-books until its new settle, later than the first.
    set(&window, cx, |k| k.on[0] = false);
    while elapsed <= first_settle + Duration::from_millis(96) {
        frame(&window, cx, 16);
        elapsed += Duration::from_millis(16);
    }
    let [a, _] = *seen.borrow().last().expect("rendered");
    assert!(a > 0.0, "still travelling back at {elapsed:?}: {a}");
    assert_eq!(regions(&window, cx), 1, "its slot is still held");

    set(&window, cx, |k| k.on[1] = true);
    let [_, b] = *seen.borrow().last().expect("rendered");
    assert_eq!(b, TRAVEL, "a second region starts at its end");
}
