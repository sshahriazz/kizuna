//! The launch screen (slice 1.12): what the main window shows while the app
//! gets ready, so nobody ever looks at a blank or frozen window.
//!
//! It is the first thing drawn in the main window (no second window, no
//! white flash), over the screen being prepared behind it:
//!
//! - **Draw-on, then breathe.** The mark's two rings draw on (600 ms), their
//!   tails fade in, then a glow breathes behind them for as long as loading
//!   takes. Under reduced motion the mark stands still, complete.
//! - **Every launch, short.** The intro always plays once; the screen stays
//!   only as long as the work beyond it takes, then fades up and out while
//!   the app shows underneath.
//! - **Says what it is doing**, once it is worth saying (after 600 ms):
//!   "Restoring your session…", "Connecting to the server…", "Loading your
//!   workspaces…". Screen readers hear the same, politely.
//! - **Never stuck.** After 5 s: "Taking longer than usual", with Retry,
//!   Work offline (into the app now, on what this device saved; the
//!   connection keeps trying) and Details (each step and how long it took).
//!
//! The steps are run by the window ([`crate::app_view::AppView`]); this view
//! draws them. Developer → Replay launch picks what the simulated connection
//! does ([`Outcome`]); `--launch=<slow|stuck|offline>` does the same at start.

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, App, Bounds, Context, EventEmitter, FocusHandle, Focusable,
    Global, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder, Pixels,
    Point, Render, Role, StatefulInteractiveElement as _, Styled as _, Task, Window, canvas, div,
    point, px,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen::{self, Place, ScreenInfo};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{
    ActiveTheme as _, FocusNext, FocusPrev, Theme, a11y, heading, motion, text, toolbar, typography,
};

/// The launch screen, in the inventory (Developer → Go to a screen holds it
/// at "Taking longer than usual").
pub const SCREENS: [ScreenInfo; 1] = [ScreenInfo {
    id: "app.launch",
    name: "Launch screen",
    area: "Onboarding",
    place: Place::Window,
    covers: &[
        "Launch screen",
        "Launch screen › animated mark",
        "Launch screen › what it is loading",
        "Launch screen › taking longer than usual: retry or work offline",
        "Launch screen › details",
    ],
    path: "Every start of the app (Developer → Replay launch)",
}];

// ── timing ──────────────────────────────────────────────────────────────────

/// The rings draw on.
pub const INTRO: Duration = Duration::from_millis(600);
/// Then their tails fade in; the intro is over.
pub const TAILS: Duration = Duration::from_millis(120);
/// What it is loading shows from then on (quicker launches say nothing).
pub const STATUS_AFTER: Duration = Duration::from_millis(600);
/// "Taking longer than usual", with a way out.
pub const SLOW_AFTER: Duration = Duration::from_secs(5);
/// One breath of the glow.
pub const BREATH: Duration = Duration::from_millis(2400);
/// The screen fades up and out ("fast in, gentle out").
pub const EXIT: Duration = motion::MODERATE;
/// How far the mark rises as it leaves, in pixels.
const EXIT_RISE: f32 = 12.0;
/// The mark's width, in pixels.
pub const MARK_SIZE: f32 = 112.0;

/// How long the screen must stay so the intro plays out, from `elapsed`.
#[must_use]
pub fn intro_left(elapsed: Duration) -> Duration {
    (INTRO + TAILS).saturating_sub(elapsed)
}

/// How far the rings have drawn on (0 to 1, eased) at `elapsed`.
#[must_use]
pub fn draw_progress(elapsed: Duration) -> f32 {
    motion::EASE_STANDARD.at(elapsed.as_secs_f32() / INTRO.as_secs_f32())
}

/// How visible the tails are (0 to 1) at `elapsed`: they fade in over the
/// end of the draw.
#[must_use]
pub fn tail_opacity(elapsed: Duration) -> f32 {
    let from = INTRO.saturating_sub(TAILS);
    (elapsed.saturating_sub(from).as_secs_f32() / (TAILS * 2).as_secs_f32()).clamp(0.0, 1.0)
}

/// The glow's breath (0 to 1) at `elapsed`: still during the intro, then a
/// slow in and out from nothing.
#[must_use]
pub fn breath(elapsed: Duration) -> f32 {
    let Some(since) = elapsed.checked_sub(INTRO + TAILS) else {
        return 0.0;
    };
    let phase = since.as_secs_f32() % BREATH.as_secs_f32() / BREATH.as_secs_f32();
    0.5 - 0.5 * (phase * TAU).cos()
}

// ── steps ───────────────────────────────────────────────────────────────────

/// What the app does before its first screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Who was signed in on this device. Mock: known at start
    /// (`--onboarding` starts signed out). Live (slices 2.3, 3.1): the
    /// refresh token from the OS keychain, exchanged with the identity server.
    Session,
    /// The connection to the server is up (or there is no network: the app
    /// opens on what this device saved).
    Connect,
    /// The workspaces and the screen behind are ready. Mock: the made-up
    /// directory. Live (slice 4.1): the workspace list and the last channel.
    Workspaces,
}

impl Step {
    /// What the screen says while this step runs.
    #[must_use]
    pub fn status(self) -> &'static str {
        match self {
            Self::Session => "Restoring your session…",
            Self::Connect => "Connecting to the server…",
            Self::Workspaces => "Loading your workspaces…",
        }
    }

    /// The step's name in Details.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Session => "Restore your session",
            Self::Connect => "Connect to the server",
            Self::Workspaces => "Load your workspaces",
        }
    }
}

/// A step that started, and how long it took once done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub step: Step,
    pub started: Instant,
    pub took: Option<Duration>,
}

/// "3 ms", "1.2 s".
#[must_use]
pub fn duration_label(d: Duration) -> String {
    if d < Duration::from_secs(1) {
        format!("{} ms", d.as_millis())
    } else {
        format!("{:.1} s", d.as_secs_f32())
    }
}

// ── the simulated connection (Developer → Replay launch) ────────────────────

/// What the simulated connection does while the app starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Outcome {
    /// Connects as the server does (300 ms).
    #[default]
    Normal,
    /// Connects 2.5 s late: the status line shows.
    Slow,
    /// Never connects: "Taking longer than usual" after 5 s.
    Stuck,
    /// No network: the app opens at once on what this device saved.
    Offline,
}

/// How much later [`Outcome::Slow`] connects.
pub const SLOW_EXTRA: Duration = Duration::from_millis(2500);

impl Outcome {
    pub const ALL: [Self; 4] = [Self::Normal, Self::Slow, Self::Stuck, Self::Offline];

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Slow => "slow",
            Self::Stuck => "stuck",
            Self::Offline => "offline",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Slow => "Slow (2.5 s late)",
            Self::Stuck => "Stuck (never connects)",
            Self::Offline => "Offline",
        }
    }

    /// `--launch=<id>` among the program's arguments.
    #[must_use]
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Option<Self> {
        args.into_iter().find_map(|a| {
            let id = a.strip_prefix("--launch=")?.to_owned();
            Self::ALL.into_iter().find(|o| o.id() == id)
        })
    }
}

struct CurrentOutcome(Outcome);

impl Global for CurrentOutcome {}

/// What the next launch's connection does.
pub fn set_outcome(outcome: Outcome, cx: &mut App) {
    cx.set_global(CurrentOutcome(outcome));
}

#[must_use]
pub fn outcome(cx: &App) -> Outcome {
    cx.try_global::<CurrentOutcome>()
        .map_or_else(Outcome::default, |o| o.0)
}

// ── time to first frame ─────────────────────────────────────────────────────

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// Notes when the process started (first thing in `run`), for the log line
/// that says how long the first frame and the ready app took.
pub fn mark_process_start() {
    let _ = PROCESS_START.set(Instant::now());
}

/// Wall-clock time since the process started (zero if never marked).
fn since_process_start() -> Duration {
    PROCESS_START.get().map_or(Duration::ZERO, Instant::elapsed)
}

// ── the view ────────────────────────────────────────────────────────────────

/// What the launch screen asks of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchEvent {
    /// Try the step that is taking long again.
    Retry,
    /// Stop waiting: open the app on what this device saved.
    WorkOffline,
}

pub struct LaunchScreen {
    /// When the screen first showed (the executor's clock: tests move it).
    shown: Instant,
    records: Vec<Record>,
    /// "Taking longer than usual" is showing.
    slow: bool,
    details_open: bool,
    /// Fading out; the window removes it after [`EXIT`].
    leaving: bool,
    logged_first_frame: bool,
    root: FocusHandle,
    retry_button: FocusHandle,
    offline_button: FocusHandle,
    details_button: FocusHandle,
    _timers: Vec<Task<()>>,
}

impl EventEmitter<LaunchEvent> for LaunchScreen {}

impl LaunchScreen {
    #[must_use]
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = cx.background_executor().now();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut view = Self {
            shown: now,
            records: Vec::new(),
            slow: false,
            details_open: false,
            leaving: false,
            logged_first_frame: false,
            root: cx.focus_handle(),
            retry_button: stop(cx),
            offline_button: stop(cx),
            details_button: stop(cx),
            _timers: Vec::new(),
        };
        view.arm_timers(window, cx);
        view
    }

    /// Held at "Taking longer than usual" while connecting (Developer → Go
    /// to a screen; the snapshot tests): no timers, the intro over.
    #[must_use]
    pub fn held(cx: &mut Context<Self>) -> Self {
        let now = cx.background_executor().now();
        let shown = now.checked_sub(SLOW_AFTER).unwrap_or(now);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            shown,
            records: vec![
                Record {
                    step: Step::Session,
                    started: shown,
                    took: Some(Duration::from_millis(2)),
                },
                Record {
                    step: Step::Connect,
                    started: shown,
                    took: None,
                },
            ],
            slow: true,
            details_open: false,
            leaving: false,
            logged_first_frame: true,
            root: cx.focus_handle(),
            retry_button: stop(cx),
            offline_button: stop(cx),
            details_button: stop(cx),
            _timers: Vec::new(),
        }
    }

    /// Redraws when the status line is due, and turns slow after
    /// [`SLOW_AFTER`] unless done (frames alone don't come under reduced
    /// motion).
    fn arm_timers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let status = cx.spawn_in(window, async move |view, cx| {
            cx.background_executor().timer(STATUS_AFTER).await;
            let _ = view.update(cx, |_, cx| cx.notify());
        });
        let slow = cx.spawn_in(window, async move |view, cx| {
            cx.background_executor().timer(SLOW_AFTER).await;
            let _ = view.update(cx, |view, cx| view.turn_slow(cx));
        });
        self._timers = vec![status, slow];
    }

    fn turn_slow(&mut self, cx: &mut Context<Self>) {
        if self.leaving || self.current().is_none_or(|r| r.step == Step::Workspaces) {
            return;
        }
        // Focus stays where it is (Tab reaches Retry); screen readers hear it.
        self.slow = true;
        cx.notify();
    }

    /// `step` has started.
    pub fn begin(&mut self, step: Step, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.records.retain(|r| r.step != step);
        self.records.push(Record {
            step,
            started: now,
            took: None,
        });
        cx.notify();
    }

    /// `step` is done.
    pub fn finish(&mut self, step: Step, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if let Some(r) = self.records.iter_mut().find(|r| r.step == step) {
            r.took = Some(now.saturating_duration_since(r.started));
        }
        cx.notify();
    }

    /// The step running now, if any.
    #[must_use]
    pub fn current(&self) -> Option<&Record> {
        self.records.iter().rev().find(|r| r.took.is_none())
    }

    /// Whether `step` has started (this attempt or before).
    #[must_use]
    pub fn reached(&self, step: Step) -> bool {
        self.records.iter().any(|r| r.step == step)
    }

    /// The steps so far.
    #[must_use]
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    #[must_use]
    pub fn is_slow(&self) -> bool {
        self.slow
    }

    #[must_use]
    pub fn is_leaving(&self) -> bool {
        self.leaving
    }

    /// How long the screen has shown.
    #[must_use]
    pub fn elapsed(&self, cx: &App) -> Duration {
        cx.background_executor()
            .now()
            .saturating_duration_since(self.shown)
    }

    /// What the status line says now, if anything: nothing in the first
    /// [`STATUS_AFTER`] or while leaving.
    #[must_use]
    pub fn status(&self, cx: &App) -> Option<&'static str> {
        if self.leaving || self.elapsed(cx) < STATUS_AFTER {
            return None;
        }
        self.current().map(|r| r.step.status())
    }

    /// Waits again from now (Retry): "Taking longer than usual" goes until
    /// another [`SLOW_AFTER`] has passed.
    pub fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.slow = false;
        self.arm_timers(window, cx);
        cx.notify();
    }

    /// Starts fading out.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.leaving = true;
        self._timers.clear();
        let total: Duration = self.records.iter().filter_map(|r| r.took).sum();
        let steps = self
            .records
            .iter()
            .map(|r| {
                format!(
                    "{} {}",
                    r.step.name().to_lowercase(),
                    r.took.map_or_else(|| "skipped".into(), duration_label)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        log::info!(
            "launch: ready {} after the process started ({steps}; {} of work)",
            duration_label(since_process_start()),
            duration_label(total)
        );
        cx.notify();
    }

    fn details(&self, theme: &Theme, cx: &App) -> impl IntoElement + use<> {
        let now = cx.background_executor().now();
        let lines = self.records.iter().enumerate().map(|(i, r)| {
            let how = match r.took {
                Some(took) => format!("done in {}", duration_label(took)),
                None => format!(
                    "waiting, {} so far",
                    duration_label(now.saturating_duration_since(r.started))
                ),
            };
            text::readable(
                ("launch-detail", i),
                format!("{}: {how}", r.step.name()),
                text::secondary,
                theme,
            )
        });
        div()
            .id("launch-details")
            .role(Role::List)
            .aria_label("What Kizuna did so far")
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .children(lines)
    }

    fn slow_panel(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let what = self.current().map_or("getting ready", |r| match r.step {
            Step::Session => "restoring your session",
            Step::Connect => "connecting to the server",
            Step::Workspaces => "loading your workspaces",
        });
        let open = self.details_open;
        div()
            .id("launch-slow")
            .debug_selector(|| "launch-slow".into())
            .role(Role::Group)
            .aria_label("Taking longer than usual")
            .flex()
            .flex_col()
            .items_center()
            .gap(px(space::S3))
            .max_w(px(400.0))
            .child(heading::title(
                "launch-slow-title",
                "Taking longer than usual",
                1,
                &typography::TITLE_3,
                theme,
            ))
            .child(
                text::readable(
                    "launch-slow-body",
                    format!(
                        "Kizuna is still {what}. Try again, or work offline with what's \
                         saved on this device; it keeps trying in the background."
                    ),
                    text::secondary,
                    theme,
                )
                .text_center(),
            )
            .child(
                toolbar::actions()
                    .justify_center()
                    .child(
                        button(
                            "launch-retry",
                            "Retry",
                            ButtonStyle::Primary,
                            &self.retry_button,
                            theme,
                        )
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.retry(window, cx);
                            cx.emit(LaunchEvent::Retry);
                        })),
                    )
                    .child(
                        button(
                            "launch-offline",
                            "Work offline",
                            ButtonStyle::Secondary,
                            &self.offline_button,
                            theme,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(LaunchEvent::WorkOffline))),
                    )
                    .child(
                        button(
                            "launch-details-toggle",
                            "Details",
                            ButtonStyle::Ghost,
                            &self.details_button,
                            theme,
                        )
                        .trailing_icon(if open {
                            Icon::ChevronUp
                        } else {
                            Icon::ChevronDown
                        })
                        .aria_expanded(open)
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.details_open = !view.details_open;
                            cx.notify();
                        })),
                    ),
            )
            .when_some(open.then(|| self.details(theme, cx)), |d, details| {
                d.child(details)
            })
    }
}

impl Focusable for LaunchScreen {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for LaunchScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.logged_first_frame {
            self.logged_first_frame = true;
            log::info!(
                "launch: first frame {} after the process started",
                duration_label(since_process_start())
            );
        }
        let theme = cx.theme().clone();
        let c = theme.colors;
        let still = cx.reduce_motion();
        let elapsed = self.elapsed(cx);
        let animating = !still && !self.leaving;
        if animating {
            window.request_animation_frame();
        }
        let (drawn, tails, glow) = if still {
            (1.0, 1.0, 0.0)
        } else {
            (
                draw_progress(elapsed),
                tail_opacity(elapsed),
                breath(elapsed),
            )
        };
        let status = self.status(cx);
        let slow = self.slow && !self.leaving;
        let app_name = kizuna_build_info::app_name();
        let color = c.accent_solid;
        let mark = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint_mark(bounds, drawn, tails, glow, color, window),
        )
        .w(px(MARK_SIZE))
        .h(px(MARK_SIZE * MARK_ASPECT));
        let mark = div()
            .id("launch-mark")
            .role(Role::ProgressIndicator)
            .aria_label(format!("Starting {app_name}"))
            .child(mark);
        let mark = if self.leaving {
            mark.with_animation(
                "launch-mark-exit",
                Animation::new(EXIT).with_easing(motion::EASE_EXIT.easing()),
                |el, t| el.relative().top(px(-EXIT_RISE * t)),
            )
            .into_any_element()
        } else {
            mark.into_any_element()
        };
        // What screen readers hear: the status, then the slow message.
        let spoken = if slow {
            Some("Taking longer than usual. Retry, work offline, or show details.")
        } else {
            status
        };
        let status_line = (!slow)
            .then_some(status)
            .flatten()
            .map(|s| text::readable("launch-status", s, text::secondary, &theme));
        let root = div()
            .id("launch")
            .key_context("Launch")
            .track_focus(&self.root)
            .debug_selector(|| "launch".into())
            .role(Role::Main)
            .aria_label(app_name)
            .absolute()
            .inset_0()
            .size_full()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(space::S6))
            .px(px(space::S6))
            .bg(c.bg_app)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .child(screen::marker("app.launch", cx))
            .children(spoken.map(|s| a11y::live_region("launch-live", s, false)))
            .child(mark)
            // The line keeps its height, so the mark doesn't jump when it shows.
            .child(
                div()
                    .h(px(20.0))
                    .flex()
                    .items_center()
                    .children(status_line),
            )
            .children(slow.then(|| self.slow_panel(&theme, cx)));
        if self.leaving {
            root.with_animation(
                "launch-exit",
                Animation::new(EXIT).with_easing(motion::EASE_EXIT.easing()),
                |el, t| el.opacity(1.0 - t),
            )
            .into_any_element()
        } else {
            root.into_any_element()
        }
    }
}

// ── the mark ────────────────────────────────────────────────────────────────
//
// The app icon's mark (deploy/desktop/make_icons.py), in its units: two
// ring-shaped speech bubbles of radius 0.36, linked like a chain, each with
// a short tail off its outer, lower side. Where they cross, the one behind
// stops short of the one in front, so they interlock.

/// Bubble radius, centre offset from the middle, centre height.
const R: f32 = 0.36;
const OFF: f32 = 0.215;
const CY: f32 = -0.04;
/// Ring stroke width and the gap where one ring passes under the other.
const STROKE: f32 = 0.125;
const GAP: f32 = 0.075;
/// The mark's extent (left, top, right, bottom).
const BOX: [f32; 4] = [-0.80, -0.62, 0.80, 0.68];
/// Height over width.
const MARK_ASPECT: f32 = (BOX[3] - BOX[1]) / (BOX[2] - BOX[0]);
/// Strokes that make up the glow.
const GLOW_LAYERS: usize = 6;
/// Where each ring starts drawing: at its tail, 52° below the outward
/// horizontal.
const TAIL_ANGLE: f32 = 52.0 * PI / 180.0;

/// The rings' crossings: how far above and below the centres they are, and
/// the angle each ring's radius makes with the horizontal there.
fn crossing() -> (f32, f32) {
    let h = (R * R - OFF * OFF).sqrt();
    (h, h.atan2(OFF))
}

/// One ring as it is drawn on: `(start, sweep)` angles in radians, y down
/// (positive sweeps clockwise on screen), and the arcs it shows after
/// `drawn` (0 to 1) of it, leaving out `hidden` (centre, half-width) where
/// it passes under the other ring.
#[must_use]
pub fn visible_arcs(start: f32, dir: f32, drawn: f32, hidden: (f32, f32)) -> Vec<(f32, f32)> {
    let length = TAU * drawn.clamp(0.0, 1.0);
    if length <= 0.0 {
        return Vec::new();
    }
    // The hidden stretch, in distance travelled from `start`.
    let at = (dir * (hidden.0 - start)).rem_euclid(TAU);
    let (a, b) = (at - hidden.1, at + hidden.1);
    let mut spans = Vec::new();
    let mut keep = |from: f32, to: f32| {
        if to - from > 1e-4 {
            spans.push((from, to));
        }
    };
    if a < 0.0 {
        // The hidden stretch wraps past the start.
        keep(b.max(0.0), length.min(a + TAU));
    } else {
        keep(0.0, length.min(a));
        keep(b, length.min(TAU));
    }
    spans
        .into_iter()
        .map(|(from, to)| (start + dir * from, dir * (to - from)))
        .collect()
}

/// Both rings' visible arcs after `drawn`: (centre x, arcs) for the left,
/// then the right. The left ring is in front at the top crossing, the
/// right one at the bottom.
#[must_use]
pub fn rings(drawn: f32) -> [(f32, Vec<(f32, f32)>); 2] {
    let (_, angle) = crossing();
    // Each ring's radius meets the other at this angle; the hidden stretch
    // spans the other's stroke and the gap either side.
    let meet = 2.0 * angle;
    let half = (STROKE / 2.0 + GAP) / (R * meet.sin().abs().max(0.2));
    [
        // The left ring: starts at its tail (lower left), drawn anticlockwise;
        // under the right ring at the bottom crossing.
        (
            -OFF,
            visible_arcs(PI - TAIL_ANGLE, -1.0, drawn, (angle, half)),
        ),
        // The right ring: starts at its tail (lower right), drawn clockwise;
        // under the left ring at the top crossing.
        (
            OFF,
            visible_arcs(TAIL_ANGLE, 1.0, drawn, (-(PI - angle), half)),
        ),
    ]
}

/// Each bubble's tail: a short wedge off its outer, lower side.
fn tail(side: f32) -> [(f32, f32); 3] {
    let cx = side * OFF;
    let at = |deg: f32, dist: f32| {
        let a = deg * PI / 180.0;
        (cx + side * dist * a.cos(), CY + dist * a.sin())
    };
    [at(28.0, R), at(72.0, R), at(52.0, R + STROKE / 2.0 + 0.13)]
}

fn paint_mark(
    bounds: Bounds<Pixels>,
    drawn: f32,
    tails: f32,
    glow: f32,
    color: Hsla,
    window: &mut Window,
) {
    let scale = f32::from(bounds.size.width) / (BOX[2] - BOX[0]);
    let origin = bounds.origin;
    let to_px = |(x, y): (f32, f32)| -> Point<Pixels> {
        point(
            origin.x + px((x - BOX[0]) * scale),
            origin.y + px((y - BOX[1]) * scale),
        )
    };
    let arc = |cx: f32, start: f32, sweep: f32, width: f32| -> Option<gpui::Path> {
        let mut path = PathBuilder::stroke(px(width * scale));
        let at = |a: f32| to_px((cx + R * a.cos(), CY + R * a.sin()));
        let radii = point(px(R * scale), px(R * scale));
        path.move_to(at(start));
        // At most a quarter turn per piece, so no piece is ambiguous.
        let pieces = (sweep.abs() / (PI / 2.0)).ceil().max(1.0);
        let step = sweep / pieces;
        let mut a = start;
        for _ in 0..pieces as usize {
            a += step;
            path.arc_to(radii, px(0.0), false, step > 0.0, at(a));
        }
        path.build().ok()
    };
    let rings = rings(drawn);
    // The glow: wide, faint strokes round both rings, breathing.
    if glow > 0.0 {
        // Many faint layers, widest first, so it fades out smoothly.
        for layer in (1..=GLOW_LAYERS).rev() {
            let width = STROKE * (1.0 + 3.0 * layer as f32 / GLOW_LAYERS as f32);
            let alpha = 0.035;
            // Whole circles (it only breathes once the rings are drawn), so
            // the halo has no notches where one ring passes under the other.
            for cx in [-OFF, OFF] {
                if let Some(p) = arc(cx, 0.0, TAU, width) {
                    window.paint_path(p, color.opacity(alpha * glow));
                }
            }
        }
    }
    for (cx, arcs) in &rings {
        for &(start, sweep) in arcs {
            if let Some(p) = arc(*cx, start, sweep, STROKE) {
                window.paint_path(p, color);
            }
        }
    }
    if tails > 0.0 {
        for side in [-1.0, 1.0] {
            let [a, b, c] = tail(side);
            let mut path = PathBuilder::fill();
            path.move_to(to_px(a));
            path.line_to(to_px(b));
            path.line_to(to_px(c));
            path.close();
            if let Ok(p) = path.build() {
                window.paint_path(p, color.opacity(tails));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_intro_plays_out_then_breathes() {
        assert_eq!(draw_progress(Duration::ZERO), 0.0);
        assert_eq!(draw_progress(INTRO), 1.0);
        assert_eq!(tail_opacity(Duration::ZERO), 0.0);
        assert_eq!(tail_opacity(INTRO + TAILS), 1.0);
        assert_eq!(breath(INTRO), 0.0, "still during the intro");
        let mid = breath(INTRO + TAILS + BREATH / 2);
        assert!((mid - 1.0).abs() < 1e-3, "a full breath halfway: {mid}");
        assert_eq!(intro_left(Duration::ZERO), INTRO + TAILS);
        assert_eq!(intro_left(Duration::from_secs(3)), Duration::ZERO);
    }

    #[test]
    fn nothing_is_drawn_before_the_start() {
        assert!(rings(0.0).iter().all(|(_, arcs)| arcs.is_empty()));
    }

    #[test]
    fn each_ring_leaves_one_gap_where_it_passes_under() {
        let (_, angle) = crossing();
        for (cx, arcs) in rings(1.0) {
            assert_eq!(arcs.len(), 2, "two arcs around one gap ({cx})");
            let drawn: f32 = arcs.iter().map(|(_, s)| s.abs()).sum();
            assert!(
                drawn > TAU * 0.8 && drawn < TAU,
                "most of the ring: {drawn}"
            );
            // The left ring hides at the bottom crossing, the right at the top.
            let hidden = if cx < 0.0 { angle } else { -(PI - angle) };
            for &(start, sweep) in &arcs {
                let (lo, hi) = if sweep > 0.0 {
                    (start, start + sweep)
                } else {
                    (start + sweep, start)
                };
                let inside = (0..=4).any(|k| {
                    let h = hidden + (k as f32 - 2.0) * TAU;
                    h > lo + 1e-3 && h < hi - 1e-3
                });
                assert!(!inside, "ring at {cx} draws over its gap");
            }
        }
    }

    #[test]
    fn the_rings_draw_on_from_their_tails_mirrored() {
        // A tenth of a turn: before either reaches its gap (the interlock
        // turns, it doesn't mirror, so the left ring meets its gap first).
        let [(_, left), (_, right)] = rings(0.1);
        assert_eq!(left.len(), 1);
        assert_eq!(right.len(), 1);
        let (ls, lsweep) = left[0];
        let (rs, rsweep) = right[0];
        assert!((ls - (PI - rs)).abs() < 1e-5, "mirrored starts");
        assert!((lsweep + rsweep).abs() < 1e-5, "mirrored sweeps");
        assert!((rsweep - TAU * 0.1).abs() < 1e-4);
    }

    #[test]
    fn the_tails_point_down_and_out() {
        for side in [-1.0_f32, 1.0] {
            let [_, _, tip] = tail(side);
            assert!(tip.0 * side > OFF + R * 0.4, "outward");
            assert!(tip.1 > CY + R * 0.5, "downward");
            assert!(tip.0 >= BOX[0] && tip.0 <= BOX[2] && tip.1 <= BOX[3]);
        }
    }

    #[test]
    fn launch_outcome_from_the_command_line() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            Outcome::from_args(args(&["kizuna", "--launch=stuck"])),
            Some(Outcome::Stuck)
        );
        assert_eq!(Outcome::from_args(args(&["--launch=nope"])), None);
        assert_eq!(Outcome::from_args(args(&["--onboarding"])), None);
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration_label(Duration::from_millis(3)), "3 ms");
        assert_eq!(duration_label(Duration::from_millis(5240)), "5.2 s");
    }
}
