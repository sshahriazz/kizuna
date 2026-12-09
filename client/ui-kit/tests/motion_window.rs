//! Motion in a headless GPUI window (docs/04 §7): a spring toggled twice turns back without a
//! jump; presence under reduce motion takes the reduced fade and under zeroed motion is there
//! at once; the leaf budget starts a ninth overlay at its end. Frames are delivered by hand
//! (tests have no frame loop): advance the clock, run the frame callbacks, let views render.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window,
    WindowHandle, div, px,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::motion::choreography::{self, Sprung};
use kizuna_ui_kit::motion::{Phase, Presence, PresenceSample, Spring};
use kizuna_ui_kit::theme::{self, Preferences};

const TRAVEL: f32 = 20.0;

/// Each render's presence samples.
type Seen = Rc<RefCell<Vec<Vec<PresenceSample>>>>;

struct Knob {
    on: bool,
    spring: Spring,
    seen: Rc<RefCell<Vec<f32>>>,
}

impl Render for Knob {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let policy = choreography::sprung(&cx.theme().motion, Sprung::SwitchKnob);
        let target = if self.on { TRAVEL } else { 0.0 };
        let x: f32 = self.spring.sample(target, &policy, window, cx);
        self.seen.borrow_mut().push(x);
        div().size(px(40.)).child(div().left(px(x)).size(px(10.)))
    }
}

struct Overlays {
    open: bool,
    presences: Vec<Presence>,
    seen: Seen,
}

impl Render for Overlays {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = choreography::dialog(&cx.theme().motion);
        let samples: Vec<PresenceSample> = self
            .presences
            .iter()
            .map(|p| p.sample(self.open, &dialog.presence, window, cx))
            .collect();
        self.seen.borrow_mut().push(samples);
        div().size(px(40.))
    }
}

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
}

/// One frame `ms` after the last: clock, frame callbacks, renders. Returns the callbacks run.
fn frame<V: Render + 'static>(window: &WindowHandle<V>, cx: &mut TestAppContext, ms: u64) -> usize {
    cx.executor().advance_clock(Duration::from_millis(ms));
    let ran = window
        .update(cx, |_, window, cx| window.simulate_next_frame(cx))
        .expect("the window is open");
    cx.run_until_parked();
    ran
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

#[gpui::test]
fn a_double_toggle_does_not_jump(cx: &mut TestAppContext) {
    init(cx);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let window = cx.add_window({
        let seen = seen.clone();
        move |_, _| Knob {
            on: false,
            spring: Spring::new(),
            seen,
        }
    });
    cx.run_until_parked();
    assert_eq!(*seen.borrow(), [0.0], "a new spring starts at its target");

    set(&window, cx, |knob| knob.on = true);
    for _ in 0..4 {
        frame(&window, cx, 16);
    }
    let before = *seen.borrow().last().expect("rendered");
    assert!(before > 0.0 && before < TRAVEL, "mid-flight at {before}");

    // Toggled back mid-flight: it keeps its position and its velocity, so the next frame
    // carries on a little the same way before turning around.
    set(&window, cx, |knob| knob.on = false);
    frame(&window, cx, 4);
    let after = *seen.borrow().last().expect("rendered");
    assert!(after >= before, "kept its velocity: {before} → {after}");
    assert!(after - before < 2.0, "no jump: {before} → {after}");

    let mut settled = false;
    for _ in 0..120 {
        if frame(&window, cx, 16) == 0 {
            settled = true;
            break;
        }
    }
    assert!(settled, "it stops asking for frames once settled");
    let values = seen.borrow();
    assert_eq!(values.last(), Some(&0.0));
    let largest = values
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        largest < TRAVEL / 2.0,
        "no frame jumps across the track: {largest}"
    );
}

fn overlays(cx: &mut TestAppContext, count: usize) -> (WindowHandle<Overlays>, Seen) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let window = cx.add_window({
        let seen = seen.clone();
        move |_, _| Overlays {
            open: false,
            presences: (0..count).map(|_| Presence::new()).collect(),
            seen,
        }
    });
    cx.run_until_parked();
    (window, seen)
}

fn last(seen: &Seen) -> Vec<PresenceSample> {
    seen.borrow().last().expect("rendered").clone()
}

#[gpui::test]
fn reduce_motion_gives_an_entrance_the_reduced_fade_with_no_movement(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let (window, seen) = overlays(cx, 1);
    assert_eq!(
        last(&seen)[0].phase,
        Phase::Absent,
        "nothing animates on first appearance"
    );

    set(&window, cx, |o| o.open = true);
    let first = last(&seen)[0];
    assert_eq!((first.phase, first.reduced), (Phase::Entering, true));
    let travel = cx
        .update(|cx| choreography::dialog(&cx.theme().motion).travel)
        .expect("moves");
    assert_eq!(
        travel.offset(&first).y,
        px(0.),
        "reduce motion never moves it"
    );

    let reduced = cx.update(|cx| cx.theme().motion.duration.reduced);
    frame(&window, cx, reduced.enter.as_millis() as u64 / 2);
    let half = last(&seen)[0];
    assert!(
        half.opacity() > 0.0 && half.opacity() < 1.0,
        "fading: {}",
        half.opacity()
    );
    frame(&window, cx, reduced.enter.as_millis() as u64);
    assert_eq!(last(&seen)[0].phase, Phase::Present);

    set(&window, cx, |o| o.open = false);
    assert_eq!(
        last(&seen)[0].phase,
        Phase::Exiting,
        "it fades out where it is"
    );
    frame(&window, cx, reduced.exit.as_millis() as u64 + 1);
    assert_eq!(last(&seen)[0].phase, Phase::Absent);
}

#[gpui::test]
fn zeroed_motion_shows_and_hides_at_once_and_asks_no_frame(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| theme::set_motion_zeroed(true, cx));
    let (window, seen) = overlays(cx, 1);
    set(&window, cx, |o| o.open = true);
    assert_eq!(last(&seen)[0].phase, Phase::Present);
    assert_eq!(frame(&window, cx, 16), 0, "no frame requested");
    set(&window, cx, |o| o.open = false);
    assert_eq!(last(&seen)[0].phase, Phase::Absent);
    assert_eq!(frame(&window, cx, 16), 0);
}

#[gpui::test]
fn a_leaf_past_the_budget_starts_at_its_end(cx: &mut TestAppContext) {
    init(cx);
    let limit = cx
        .update(|cx| cx.theme().motion.budget.leaf.at_once)
        .expect("leaves are capped");
    let (window, seen) = overlays(cx, limit as usize + 1);
    set(&window, cx, |o| o.open = true);
    let samples = last(&seen);
    let entering = samples
        .iter()
        .filter(|s| s.phase == Phase::Entering)
        .count();
    assert_eq!(entering, limit as usize);
    assert_eq!(
        samples.last().map(|s| s.phase),
        Some(Phase::Present),
        "the ninth is at its end"
    );
}
