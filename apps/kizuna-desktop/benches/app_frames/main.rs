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
//!
//! v1's typing and history phases wait for the composer and the message list (F-T5).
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
            floor: &floor::TYPING,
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
    ]
}

fn main() -> ExitCode {
    let mut world = World::open();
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
