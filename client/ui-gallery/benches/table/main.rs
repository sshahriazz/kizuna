//! Frame-time bench for the data table (K21, docs/04 §9.4: "G1 measures it with 100,000
//! rows"), measured as the virtual list's is (`benches/virtual_list`): 100,000 rows of twelve
//! columns, wider than the window, flicked down, read slowly with a trackpad, walked by the
//! arrow keys and Page Down, jumped to the end and back by Ctrl+End and Ctrl+Home, and scrolled
//! sideways.
//!
//! Every frame is real work: the platform's own text shaping and its GPU renderer, headless (no
//! window opens, so it is safe to run while you work), with the Gallery's setup (the default
//! identity's fonts), the clock stepping one display frame per frame and each frame running
//! the frame callbacks first.
//!
//! **Judged:** the frame's work on the UI thread (the input, layout, text shaping and paint):
//! no frame after the first few (which shape and upload every glyph once) may take longer than
//! the frame budget (`budget-frame`, 8 ms). **Reported:** the GPU drawing the frame and copying
//! it back for the bench.
//!
//! Run `just bench-table` on a quiet machine (not while building).

mod rows;

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, AppContext as _, Context, Entity, Focusable as _, HeadlessAppContext,
    IntoElement, Keystroke, ParentElement as _, PlatformInput, Render, ScrollDelta, ScrollEvent,
    Styled as _, Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::table::DataTable;

/// The virtual list bench's window.
const WIDTH: f32 = 900.0;
const HEIGHT: f32 = 800.0;
/// First frames shape and upload every glyph once: reported, not judged.
const WARM_UP: usize = 3;
/// The simulated display: 60 frames a second.
const DISPLAY_HZ: u32 = 60;

struct Host {
    table: Entity<DataTable>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.theme().colors.bg_app)
            .child(self.table.clone())
    }
}

/// What happens before a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    /// Nothing: the window redraws (the warm-up).
    Redraw,
    /// The wheel or a trackpad, by this many px across and down.
    Wheel(i32, i32),
    /// A key on the focused table.
    Key(&'static str),
}

/// Which part of the script a frame belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Open,
    Flick,
    Read,
    Arrows,
    Pages,
    Jumps,
    Sideways,
}

impl Phase {
    const JUDGED: [Self; 6] = [
        Self::Flick,
        Self::Read,
        Self::Arrows,
        Self::Pages,
        Self::Jumps,
        Self::Sideways,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Open => "opening the table",
            Self::Flick => "flick down",
            Self::Read => "reading (trackpad)",
            Self::Arrows => "arrow keys",
            Self::Pages => "page down",
            Self::Jumps => "ctrl+end / ctrl+home",
            Self::Sideways => "scrolling sideways",
        }
    }
}

/// What one frame cost.
struct Frame {
    phase: Phase,
    work: Duration,
    gpu: Duration,
    rows: usize,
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
        .open_window(size(px(WIDTH), px(HEIGHT)), |_, cx| {
            cx.new(|cx| Host {
                table: cx.new(|cx| {
                    DataTable::new(
                        "Members",
                        rows::columns(),
                        rows::ROWS,
                        |row, column, _, cx| rows::cell(row, column, cx),
                        cx,
                    )
                }),
            })
        })
        .expect("headless window");
    let table = cx
        .update(|cx| window.read(cx).map(|h| h.table.clone()))
        .expect("host");
    let budget = cx.update(|cx| cx.theme().motion.budget.frame.cpu);
    let window: AnyWindowHandle = window.into();
    cx.update_window(window, |_, window, cx| {
        let focus = table.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    })
    .expect("window");

    let frames: Vec<Frame> = script()
        .into_iter()
        .map(|(phase, input)| frame(&mut cx, window, &table, phase, input))
        .collect();
    report(&frames, budget)
}

/// The script.
fn script() -> Vec<(Phase, Input)> {
    let mut script = Vec::new();
    let mut add = |phase, input, times| script.extend(std::iter::repeat_n((phase, input), times));
    add(Phase::Open, Input::Redraw, WARM_UP);
    // A fast flick down: 120 px a frame (7,200 px/s), as the virtual list's bench.
    add(Phase::Flick, Input::Wheel(0, -120), 600);
    // Reading: a trackpad's small steps down and back up.
    add(Phase::Read, Input::Wheel(0, -8), 150);
    add(Phase::Read, Input::Wheel(0, 8), 150);
    // The keyboard: across the row and down, then by screenfuls.
    add(Phase::Arrows, Input::Key("right"), 12);
    add(Phase::Arrows, Input::Key("down"), 100);
    add(Phase::Arrows, Input::Key("left"), 12);
    add(Phase::Pages, Input::Key("pagedown"), 50);
    for _ in 0..5 {
        add(Phase::Jumps, Input::Key("ctrl-end"), 1);
        add(Phase::Jumps, Input::Key("ctrl-home"), 1);
    }
    // Sideways, across the twelve columns and back.
    add(Phase::Sideways, Input::Wheel(-24, 0), 60);
    add(Phase::Sideways, Input::Wheel(24, 0), 60);
    script
}

/// One frame: the input, then draw and render it; then the deferred work runs and the clock
/// moves on a display frame.
fn frame(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    table: &Entity<DataTable>,
    phase: Phase,
    input: Input,
) -> Frame {
    let start = Instant::now();
    let work = cx
        .update_window(window, |_, window, cx| {
            window.simulate_next_frame(cx);
            match input {
                Input::Redraw => window.refresh(),
                Input::Wheel(dx, dy) => {
                    window.dispatch_event(
                        PlatformInput::Scroll(ScrollEvent {
                            position: point(px(WIDTH / 2.0), px(HEIGHT / 2.0)),
                            delta: ScrollDelta::Pixels(point(px(dx as f32), px(dy as f32))),
                            ..Default::default()
                        }),
                        cx,
                    );
                }
                Input::Key(key) => {
                    let keystroke = Keystroke::parse(key).expect("a keystroke");
                    window.dispatch_keystroke(keystroke, cx);
                }
            }
            window.draw(cx).clear(cx);
            let drawn = start.elapsed();
            window.render_to_image().expect("GPU frame");
            drawn
        })
        .expect("window");
    let gpu = start.elapsed() - work;
    let rows = cx.update(|cx| table.read(cx).rows_on_screen().len());
    cx.advance_clock(Duration::from_secs(1) / DISPLAY_HZ);
    cx.run_until_parked();
    Frame {
        phase,
        work,
        gpu,
        rows,
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Median, p99 and max of `values`, in ms.
fn stats(mut values: Vec<Duration>) -> String {
    if values.is_empty() {
        return "no frames".to_owned();
    }
    values.sort();
    let pct = |p: f64| ms(values[((values.len() - 1) as f64 * p) as usize]);
    format!(
        "median {:.2} ms · p99 {:.2} ms · max {:.2} ms",
        pct(0.5),
        pct(0.99),
        pct(1.0)
    )
}

/// Prints the run and judges it: no judged frame over the budget.
fn report(frames: &[Frame], budget: Duration) -> ExitCode {
    let most = frames.iter().map(|f| f.rows).max().unwrap_or(0);
    println!(
        "data table · {} rows × 12 columns · at most {most} rows on screen",
        rows::ROWS
    );
    let opening: Vec<String> = frames
        .iter()
        .filter(|f| f.phase == Phase::Open)
        .map(|f| format!("{:.1} ms", ms(f.work)))
        .collect();
    println!(
        "{} (not judged): {}",
        Phase::Open.name(),
        opening.join(", ")
    );
    let judged: Vec<&Frame> = frames
        .iter()
        .filter(|f| Phase::JUDGED.contains(&f.phase))
        .collect();
    println!(
        "  frame work (judged): {}",
        stats(judged.iter().map(|f| f.work).collect())
    );
    println!(
        "  GPU and copy back:   {}",
        stats(judged.iter().map(|f| f.gpu).collect())
    );
    for phase in Phase::JUDGED {
        let work: Vec<Duration> = judged
            .iter()
            .filter(|f| f.phase == phase)
            .map(|f| f.work)
            .collect();
        println!(
            "  {:<22} {:>4} frames · {}",
            phase.name(),
            work.len(),
            stats(work)
        );
    }
    let over = judged.iter().filter(|f| f.work > budget).count();
    if over == 0 {
        println!("ok: no frame over {:.0} ms", ms(budget));
        ExitCode::SUCCESS
    } else {
        println!(
            "FAIL: {over} frames over the frame budget ({:.0} ms)",
            ms(budget)
        );
        ExitCode::FAILURE
    }
}
