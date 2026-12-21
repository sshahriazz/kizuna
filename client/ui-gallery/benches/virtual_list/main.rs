//! Frame-time bench for the v2 virtual list (T3; v1's slice 1.8 bench, ported): 100,000
//! messages, scrolled up through many pages of history (each loaded as the reader nears it),
//! jumped back to the newest, read slowly with a trackpad, and fed new messages at the bottom.
//! The script, the window and the rows' words are v1's, frame for frame, so the numbers compare
//! with v1's floor (`floor.rs`); some rows also carry a reply quote, a code block or reactions,
//! as live channels do (`row.rs`, G52), which v1's plain rows didn't. The list hints the history it loaded once the reader is still
//! (`delay-list-settle`, `hints.rs`), so that frame lands where it lands in v1's script (in the
//! arrivals) and is judged there. After the script, a resync replaces the newest page on screen
//! (a splice), reported on its own.
//!
//! Every frame is real work: the platform's own text shaping and its GPU renderer, headless (no
//! window opens, so it is safe to run while you work). The kit runs as in the app: the Gallery's
//! setup (the default identity's fonts), motion on (arrivals fade in), the clock stepping one
//! display frame per frame and each frame running the frame callbacks first.
//!
//! **Judged:** the frame's work on the UI thread (the input, layout, text shaping and paint),
//! which is what the list's size could cost:
//! - over v1's script, the median, p99 and max must be at or under v1's floor (on GPUI 0.3.16;
//!   `KIZUNA_BENCH_FLOOR=off` reports it without judging, as CI does: the floor is the owner's
//!   Mac's);
//! - no frame anywhere may take longer than the frame budget (`budget-frame`, 8 ms; v1 allowed
//!   16).
//!
//! **Reported:** the GPU drawing the frame and copying it back for the bench (a real window
//! presents without the copy). It depends on what is on screen, not on the list, and on what
//! else the machine is doing.
//!
//! Run `just bench-list` on a quiet machine (not while building). `BENCH_VERBOSE=1` prints each
//! frame over the floor's p99, with its phase and the rows loaded.

// The kit tests' made-up history, included by path: one copy of the fixture for both.
#[allow(dead_code)] // Its `row` is the kit tests' (no avatars); the bench draws v1's (`row.rs`).
#[path = "../../../ui-kit/tests/list_support/history.rs"]
mod history;

mod floor;
mod report;
mod row;

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, AppContext as _, Context, Entity, HeadlessAppContext, IntoElement,
    ParentElement as _, PlatformInput, Render, ScrollDelta, ScrollEvent, Styled as _, Subscription,
    Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::virtual_list::{VirtualList, VirtualListEvent};

use report::{Frame, Phase};

/// v1's window, so the same rows are on screen.
const WIDTH: f32 = 900.0;
const HEIGHT: f32 = 800.0;
/// First frames shape and upload every glyph once (opening the channel); reported, not judged.
const WARM_UP: usize = 3;
/// The simulated display: 60 frames a second, as v1's script was paced (7,200 px/s flicks).
const DISPLAY_HZ: u32 = 60;

struct Host {
    list: Entity<VirtualList>,
    _older: Subscription,
}

impl Host {
    /// The made-up channel's list: the newest page loaded, older pages loaded as the reader
    /// nears them.
    fn new(cx: &mut Context<Self>) -> Self {
        let list = cx.new(|cx| {
            VirtualList::new(
                "Messages in #design",
                history::MESSAGES,
                history::PAGE,
                |position, _, cx| row::message(position, cx),
                cx,
            )
        });
        let older = cx.subscribe(&list, |_, list, event: &VirtualListEvent, cx| {
            // Its whole history is below the oldest row: nothing newer is ever unloaded.
            if *event == VirtualListEvent::NeedOlder {
                list.update(cx, |l, cx| l.prepend(history::PAGE, cx));
            }
        });
        Self {
            list,
            _older: older,
        }
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.theme().colors.bg_app)
            .text_color(cx.theme().colors.text_primary)
            .child(self.list.clone())
    }
}

/// What happens before a frame.
#[derive(Clone, Copy)]
enum Input {
    /// Nothing: the window redraws (the warm-up).
    Redraw,
    Wheel(f32),
    JumpToLatest,
    NewMessage,
    /// The newest page is loaded again (a resync): spliced over the rows on screen.
    Resync,
}

fn main() -> ExitCode {
    let text_system = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.update(kizuna_ui_gallery::init);
    let window = cx
        .open_window(size(px(WIDTH), px(HEIGHT)), |_, cx| cx.new(Host::new))
        .expect("headless window");
    let list = cx
        .update(|cx| window.read(cx).map(|h| h.list.clone()))
        .expect("host");
    let budget = cx.update(|cx| cx.theme().motion.budget.frame.cpu);
    let window: AnyWindowHandle = window.into();

    let mut frames = Vec::new();
    for (phase, input) in script() {
        frames.push(frame(&mut cx, window, &list, phase, input));
    }
    let loaded = cx.update(|cx| list.read(cx).loaded());
    report::print(&frames, loaded, budget)
}

/// v1's script, then the resync.
fn script() -> Vec<(Phase, Input)> {
    let mut script = Vec::new();
    script.extend(std::iter::repeat_n((Phase::Open, Input::Redraw), WARM_UP));
    // A fast flick up through history: 120 px a frame (7,200 px/s).
    script.extend(std::iter::repeat_n(
        (Phase::Flick, Input::Wheel(120.0)),
        600,
    ));
    script.push((Phase::Jump, Input::JumpToLatest));
    // Reading: a trackpad's small steps up and back down.
    script.extend(std::iter::repeat_n((Phase::Read, Input::Wheel(8.0)), 150));
    script.extend(std::iter::repeat_n((Phase::Read, Input::Wheel(-8.0)), 150));
    // Messages arriving at the bottom.
    script.extend(std::iter::repeat_n((Phase::Arrive, Input::NewMessage), 100));
    // Not in v1's script: the newest page replaced while it is on screen.
    script.extend(std::iter::repeat_n((Phase::Resync, Input::Resync), 10));
    script
}

/// One frame: the input, then draw and render it; then the deferred work runs (older pages
/// load between frames, as they would) and the clock moves on a display frame.
fn frame(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    list: &Entity<VirtualList>,
    phase: Phase,
    input: Input,
) -> Frame {
    let loaded = cx.update(|cx| list.read(cx).loaded());
    let start = Instant::now();
    let work = cx
        .update_window(window, |_, window, cx| {
            // The display's frame callbacks first, as a real frame runs them: motion, and the
            // list checking whether the reader has been still long enough to hint.
            window.simulate_next_frame(cx);
            match input {
                Input::Redraw => window.refresh(),
                Input::Wheel(dy) => {
                    window.dispatch_event(
                        PlatformInput::Scroll(ScrollEvent {
                            position: point(px(WIDTH / 2.0), px(HEIGHT / 2.0)),
                            delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
                            ..Default::default()
                        }),
                        cx,
                    );
                }
                Input::JumpToLatest => list.update(cx, |l, cx| l.jump_to_latest(cx)),
                Input::NewMessage => list.update(cx, |l, cx| l.push(1, cx)),
                Input::Resync => list.update(cx, |l, cx| {
                    let len = l.loaded();
                    let page = history::PAGE.min(len);
                    l.splice(len - page..len, page, cx);
                }),
            }
            window.draw(cx).clear(cx);
            let drawn = start.elapsed();
            window.render_to_image().expect("GPU frame");
            drawn
        })
        .expect("window");
    let gpu = start.elapsed() - work;
    let on_screen = cx.update(|cx| list.read(cx).rows_on_screen().len());
    cx.advance_clock(Duration::from_secs(1) / DISPLAY_HZ);
    cx.run_until_parked();
    if std::env::var_os("BENCH_VERBOSE").is_some() && report::ms(work) > floor::V1_ON_0_3_16.p99 {
        eprintln!(
            "slow frame ({phase:?}): work {:.2} ms, GPU {:.1} ms, {loaded} loaded before",
            report::ms(work),
            report::ms(gpu),
        );
    }
    Frame {
        phase,
        work,
        gpu,
        on_screen,
    }
}
