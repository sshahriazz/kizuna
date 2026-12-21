//! Frame-time bench for the app's window (T5; v1's `app_frames`, on v2): the shell (rail,
//! sidebar, header, main pane, status bar) drawn with the platform's text shaping and its GPU
//! renderer, headless (no window opens, so it is safe to run while you work), on the simulated
//! server at rest (`world.rs`). Each frame is a display frame (`drive.rs`): the clock moves 16 ms,
//! the frame callbacks run (motion is on), then the input and the draw.
//!
//! The script, one frame per step, v1's where v2 has the screen:
//! - **connection** (cached frames): the round trip moves 200 times; the status bar redraws, every
//!   other region is reused. v1's nearest is typing (one region redrawn): its floor.
//! - **pointer:** the pointer down the sidebar and across the main pane (hover states).
//! - **switching:** opening v1's four channels in turn, 40 times.
//! - **panels:** the sidebar, then the right panel, closing and opening, each followed by 30
//!   frames of its spring (v1 redrew the whole window on each; v2 draws what moved).
//! - **redraw:** 100 full redraws, every cached view bypassed (a click, a focus change, a
//!   resize: `window.refresh()`).
//! - **typing:** 200 characters typed into the composer, one a frame (G52), after a first key
//!   typed unmeasured (GPUI draws the whole window once as the keyboard takes over: focus rings
//!   show, hover hides). The rail, the sidebar and the right panel never redraw; the header and
//!   the banner at most once, as the composer grows its second line and the main column lays
//!   out again (measured 2026-12-21; the headless test `composer.rs` pins the same), and the
//!   composer must hold what was typed.
//! - **history** (a second window, every channel 100,000 messages long): the wheel moves up
//!   over the message list 600 times, 120 px each, older pages loading as it nears them (G52);
//!   older messages must have loaded.
//!
//! **Judged:** each phase's frame work (the input, what it notified, layout, shaping, paint):
//! median, p99 and max at or under v1's floor (`floor.rs`; `KIZUNA_BENCH_FLOOR=off` reports it
//! without judging, as CI does), and no frame over the frame budget (`budget-frame`, 8 ms).
//! The render counts: nothing redraws at rest, and a connection update redraws the status bar
//! alone. After each phase, the frame with cached views reused is pixel for pixel the frame
//! drawn from scratch (v1's check).
//!
//! **Reported:** the GPU's picture and copy back; with the `profiler` feature (on in `just
//! bench-app`), GPUI's draw phases and the heaviest views per phase (`profile.rs`); and C16's
//! binding against events filtered by topic (`binding.rs`, ADR 038).
//!
//! Run `just bench-app` on a quiet machine (not while building).

mod binding;
mod drive;
mod floor;
mod profile;
mod report;
mod world;

use std::process::ExitCode;

use drive::{Input, Panel};
use floor::Floor;
use kizuna_desktop::shell::names;
use profile::Profile;
use report::Phase;
use world::{CHANNELS, World};

/// Full redraws before the script: every glyph shaped and uploaded once.
const WARM_UP: usize = 5;
/// Idle frames that must redraw nothing before the script.
const AT_REST: usize = 10;
/// Frames between phases (springs come to rest, replies land), not measured.
const BETWEEN: usize = 90;
/// The regions a connection update must not redraw.
const QUIET: [&str; 6] = [
    names::RAIL_VIEW,
    names::SIDEBAR_VIEW,
    names::HEADER_VIEW,
    names::MAIN_VIEW,
    names::DETAILS_VIEW,
    names::BANNER_VIEW,
];

/// The phases checked for what they redraw.
const CONNECTION: &str = "connection (cached)";
const PANELS: &str = "panels";
const TYPING: &str = "typing";
const HISTORY: &str = "history (100,000)";
/// The most each region outside the composer may redraw while it types. Measured 2026-12-21
/// before the unmeasured first key: rail 1, sidebar 1, header 2, banner 2, the first of each
/// the keyboard-modality redraw. What is left: the header and the banner (thin, drawn with the
/// main column) once as the composer grows its second line in 200 characters; nothing else
/// outside the composer draws, the draft's sync included (it waits for the keys to stop).
const QUIET_TYPING: [(&str, u64); 5] = [
    (names::RAIL_VIEW, 0),
    (names::SIDEBAR_VIEW, 0),
    (names::DETAILS_VIEW, 0),
    (names::HEADER_VIEW, 1),
    (names::BANNER_VIEW, 1),
];
/// What the typing phase types, again and again.
const WORDS: &str = "The launch checklist is ready for review, see the notes in design. ";
/// Characters typed, and the fewest the composer must hold after.
const TYPED: usize = 200;
const TYPED_KEPT: usize = 150;
/// Every channel's length in the history window (v1's).
const HISTORY_LENGTH: u64 = 100_000;
/// The wheel's steps and each one's px (up: older).
const WHEEL_STEPS: usize = 600;
const WHEEL_PX: f32 = 120.0;

/// A phase: its name, its floor and its frames' inputs.
struct Step {
    name: &'static str,
    floor: &'static Floor,
    inputs: Vec<Input>,
}

fn script(world: &World) -> Vec<Step> {
    let connection = (0..200).map(|i| Input::Rtt(20 + (i % 40))).collect();
    // Down the sidebar, then across the main pane (v1's path).
    let pointer = (0..120)
        .map(|i| Input::Pointer(150.0, 80.0 + i as f32 * 5.0))
        .chain((0..120).map(|i| Input::Pointer(700.0, 100.0 + i as f32 * 4.0)))
        .collect();
    let switching = world
        .channels
        .iter()
        .cycle()
        .take(40)
        .map(|c| Input::Open(*c))
        .collect();
    let mut panels = Vec::new();
    for panel in [Panel::Sidebar, Panel::Sidebar, Panel::Right, Panel::Right] {
        panels.push(Input::Toggle(panel));
        panels.extend(std::iter::repeat_n(Input::Tick, 30));
    }
    vec![
        Step {
            name: CONNECTION,
            floor: &floor::CONNECTION,
            inputs: connection,
        },
        Step {
            name: "pointer",
            floor: &floor::POINTER,
            inputs: pointer,
        },
        Step {
            name: "switching",
            floor: &floor::SWITCHING,
            inputs: switching,
        },
        Step {
            name: PANELS,
            floor: &floor::PANELS,
            inputs: panels,
        },
        Step {
            name: "full redraw",
            floor: &floor::REDRAW,
            inputs: vec![Input::Redraw; 100],
        },
        Step {
            name: TYPING,
            floor: &floor::TYPING,
            inputs: WORDS.chars().cycle().take(TYPED).map(Input::Key).collect(),
        },
    ]
}

/// The history window's one phase.
fn history() -> Step {
    Step {
        name: HISTORY,
        floor: &floor::HISTORY,
        inputs: vec![Input::Wheel(WHEEL_PX); WHEEL_STEPS],
    }
}

fn main() -> ExitCode {
    let mut world = World::open(0);
    let budget = world.budget();
    let before = world.counts.snapshot();
    world.settle(AT_REST);
    let at_rest = world.counts.since(&before);
    for _ in 0..WARM_UP {
        world.frame(Input::Redraw);
    }

    let mut phases = Vec::new();
    for step in script(&world) {
        phases.push(run(&mut world, step));
        world.settle(BETWEEN);
    }
    drop(world);

    let mut world = World::open(HISTORY_LENGTH);
    for _ in 0..WARM_UP {
        world.frame(Input::Redraw);
    }
    phases.push(run(&mut world, history()));
    drop(world);

    let runs = binding::compare();
    report::print(&phases, &at_rest, &runs, budget)
}

/// Runs a phase: its frames, then its render counts, the profiler's lines and the stale check.
fn run(world: &mut World, step: Step) -> Phase {
    let frames_in = step.inputs.len() as u64;
    let last_open = step.inputs.iter().rev().find_map(|input| match input {
        Input::Open(channel) => Some(*channel),
        _ => None,
    });
    if step.name == TYPING {
        world.focus_composer();
        // The keyboard takes over: GPUI's one whole-window redraw, before the measure.
        let _ = world.frame(Input::Key('T'));
        world.settle(2);
    }
    let oldest = world.oldest_loaded();
    let before = world.counts.snapshot();
    let profile = Profile::start(&mut world.cx);
    let frames = step.inputs.into_iter().map(|i| world.frame(i)).collect();
    let profile = profile.report();
    let redrawn = world.counts.since(&before);
    let stale = world.stale_pixels();

    let mut problems = Vec::new();
    if step.name == CONNECTION {
        let status = redrawn.get(names::STATUS_BAR_VIEW).copied().unwrap_or(0);
        if status != frames_in {
            problems.push(format!(
                "the status bar redrew {status} times in {frames_in} updates"
            ));
        }
        for quiet in QUIET.iter().filter(|q| redrawn.contains_key(*q)) {
            problems.push(format!("{quiet} redrew on a connection update"));
        }
    }
    if let Some(channel) = last_open {
        let open = world.cx.update(|cx| {
            let nav = world.shell.read(cx).nav().clone();
            nav.read(cx).channel()
        });
        if open != Some(channel) {
            let at = world.channels.iter().position(|c| *c == channel);
            let name = at.map_or("the last channel", |at| CHANNELS[at]);
            problems.push(format!("#{name} isn't open at the end"));
        }
    }
    if step.name == TYPING {
        let kept = world.composer_chars();
        if kept < TYPED_KEPT {
            problems.push(format!(
                "the composer holds {kept} of {TYPED} characters typed"
            ));
        }
        for (quiet, most) in QUIET_TYPING {
            let times = redrawn.get(quiet).copied().unwrap_or(0);
            if times > most {
                problems.push(format!(
                    "{quiet} redrew {times} times in {frames_in} keys (at most {most})"
                ));
            }
        }
    }
    if step.name == HISTORY {
        let now = world.oldest_loaded();
        if !matches!((oldest, now), (Some(before), Some(after)) if after < before) {
            problems.push(format!(
                "no older page loaded (oldest seq {oldest:?}, then {now:?})"
            ));
        }
    }
    if step.name == PANELS && !redrawn.contains_key(names::DETAILS_VIEW) {
        problems.push("the right panel never drew: ⌘. didn't reach the shell".to_owned());
    }
    Phase {
        name: step.name,
        floor: step.floor,
        frames,
        redrawn,
        stale,
        profile,
        problems,
    }
}
