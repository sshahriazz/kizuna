//! Frame-time bench for the virtual list (slice 1.8): the Gallery's 100 000
//! messages, scrolled up through many pages of history (each loaded as the
//! reader nears it), jumped back to the newest, read slowly with a trackpad,
//! and fed new messages at the bottom.
//!
//! Every frame is real work: the platform's own text shaping and its GPU
//! renderer, headless (no window opens, so it is safe to run while you work).
//!
//! **Judged:** the frame's work on the UI thread (the input, layout, text
//! shaping and paint), which is what the list's size could cost. Fails if
//! any frame takes longer than 16 ms.
//!
//! **Reported:** the GPU drawing the frame and copying it back for the bench
//! (a real window presents without the copy). It depends on what is on
//! screen, not on the list, and on what else the machine is doing.
//!
//! Run `just bench-list` on a quiet machine (not while building).

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, AppContext as _, Context, Entity, HeadlessAppContext, IntoElement,
    ParentElement as _, PlatformInput, Render, ScrollDelta, ScrollEvent, Styled as _, Subscription,
    Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::gallery::history;
use kizuna_ui_kit::virtual_list::VirtualList;

/// The budget: one frame at 60 Hz.
const BUDGET: Duration = Duration::from_millis(16);
/// First frames shape and upload every glyph once; reported, not judged.
const WARM_UP: usize = 3;
const WIDTH: f32 = 900.0;
const HEIGHT: f32 = 800.0;

struct Host {
    list: Entity<VirtualList>,
    _older: Subscription,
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

/// What one frame cost.
#[derive(Clone, Copy)]
struct Frame {
    /// Input, layout, shaping and paint (judged).
    work: Duration,
    /// The GPU's picture and the copy back (reported).
    gpu: Duration,
}

/// What happens before a frame.
#[derive(Clone, Copy)]
enum Input {
    Wheel(f32),
    JumpToLatest,
    NewMessage,
}

fn main() -> ExitCode {
    let text_system = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.update(kizuna_ui_kit::init);
    let window = cx
        .open_window(size(px(WIDTH), px(HEIGHT)), |_, cx| {
            cx.new(|cx| {
                let (list, older) = history::channel(cx);
                Host {
                    list,
                    _older: older,
                }
            })
        })
        .expect("headless window");
    let list = cx
        .update(|cx| window.read(cx).map(|h| h.list.clone()))
        .expect("host");
    let window: AnyWindowHandle = window.into();

    let mut script = Vec::new();
    // A fast flick up through history: 120 px a frame (7 200 px/s).
    script.extend(std::iter::repeat_n(Input::Wheel(120.0), 600));
    script.push(Input::JumpToLatest);
    // Reading: a trackpad's small steps up and back down.
    script.extend(std::iter::repeat_n(Input::Wheel(8.0), 150));
    script.extend(std::iter::repeat_n(Input::Wheel(-8.0), 150));
    // Messages arriving at the bottom.
    script.extend(std::iter::repeat_n(Input::NewMessage, 100));

    let mut frames = Vec::with_capacity(script.len() + WARM_UP);
    for _ in 0..WARM_UP {
        frames.push(frame(&mut cx, window, &list, None));
    }
    for input in script {
        frames.push(frame(&mut cx, window, &list, Some(input)));
    }
    let loaded = cx.update(|cx| list.read(cx).loaded());

    let (warm, judged) = frames.split_at(WARM_UP);
    let stats = |pick: fn(&Frame) -> Duration| {
        let mut sorted: Vec<Duration> = judged.iter().map(pick).collect();
        sorted.sort();
        let pct = |p: f64| ms(sorted[((sorted.len() - 1) as f64 * p) as usize]);
        format!(
            "median {:.2} ms · p99 {:.2} ms · max {:.2} ms",
            pct(0.5),
            pct(0.99),
            pct(1.0)
        )
    };
    let over = judged.iter().filter(|f| f.work > BUDGET).count();
    println!("virtual list · 100,000 messages · {loaded} loaded by the end");
    println!(
        "warm-up frames: {}",
        warm.iter()
            .map(|f| format!("{:.1} ms", ms(f.work)))
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!("{} frames", judged.len());
    println!("  frame work (judged): {}", stats(|f| f.work));
    println!("  GPU and copy back:   {}", stats(|f| f.gpu));
    if over == 0 {
        println!("ok: no frame over 16 ms");
        ExitCode::SUCCESS
    } else {
        println!("FAIL: {over} frames over 16 ms");
        ExitCode::FAILURE
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// One frame: the input, then draw and render it; then the deferred work
/// runs (older pages load between frames, as they would).
fn frame(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    list: &Entity<VirtualList>,
    input: Option<Input>,
) -> Frame {
    let loaded = cx.update(|cx| list.read(cx).loaded());
    let start = Instant::now();
    let work = cx
        .update_window(window, |_, window, cx| {
            match input {
                Some(Input::Wheel(dy)) => {
                    window.dispatch_event(
                        PlatformInput::Scroll(ScrollEvent {
                            position: point(px(WIDTH / 2.0), px(HEIGHT / 2.0)),
                            delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
                            ..Default::default()
                        }),
                        cx,
                    );
                }
                Some(Input::JumpToLatest) => list.update(cx, |l, cx| l.jump_to_latest(cx)),
                Some(Input::NewMessage) => list.update(cx, |l, cx| l.push(1, cx)),
                None => window.refresh(),
            }
            window.draw(cx).clear(cx);
            let drawn = start.elapsed();
            window.render_to_image().expect("GPU frame");
            drawn
        })
        .expect("window");
    let gpu = start.elapsed() - work;
    cx.run_until_parked();
    if std::env::var_os("BENCH_VERBOSE").is_some() && work + gpu > BUDGET {
        eprintln!(
            "slow frame: work {:.1} ms, GPU {:.1} ms, {loaded} loaded",
            ms(work),
            ms(gpu),
        );
    }
    Frame { work, gpu }
}
