//! `bench-emoji` (docs/04 §8.8.7 step 6, R1's rule): what a tick of the emoji clock costs with
//! 50 animated emoji on screen and 8 of them playing, at the reaction size and at the jumbo
//! size, what the picker's preview costs a tick, and what uploading new art costs, with Noto's
//! real art rasterised and uploaded as in the app, headless (no window opens, so it is safe to
//! run while you work).
//!
//! The window holds ten cached rows of five reaction-size emoji each, as a channel's reaction
//! bars are (each row an `AnyView::cached`, as the message list's rows are). Rows 0 to 7 each
//! have one emoji playing; a play that ends is asked again at once, so 8 play the whole time.
//!
//! - **Warm-up:** the first frames, the eight playing, while every rest frame and sheet is
//!   rasterised and uploaded (at most two new sheets a draw): measured and reported, not
//!   judged. Then the plays end.
//! - **Control:** nothing plays; on every second frame (the clock's 30 fps on a 60 Hz display)
//!   the same eight rows are notified, so the same views re-render with their emoji at rest.
//! - **Playing:** the clock ticks and redraws the views that painted a playing emoji.
//! - **Stills:** a picker's worth of stills (216 at `size-emoji-picker`), already rasterised,
//!   appears at once; a draw uploads at most `STILLS_A_FRAME` (24), the rest wait for the next
//!   frames. Then the same grid redrawn, uploaded (`stills.rs`).
//! - **Jumbo:** two cached rows of four jumbo emoji (a jumbo message's size) appear, warm up
//!   playing (reported) and all eight play, asked again as each ends. Each phase also counts
//!   the sheets uploaded while it measured: none, once warm, unless the picture cache let a
//!   playing sheet go and it had to be rasterised again.
//! - **Preview:** the picker opens over the rows; ↓, then → and ← in turn, play its first two
//!   cells' emoji once each in the preview; the frames the clock ticked into without a key
//!   press are the preview's ticks (`preview.rs`).
//!
//! **Judged:** each ticked frame's whole work on this thread: the timers that fired (the
//! clock's tick), the draw GPUI's headless mode makes as soon as an update leaves the window
//! dirty, the frame callbacks and the frame's own draw (cheap when nothing is dirty; the
//! control pays it too). Once warm no art is rasterised, so nothing else runs:
//! - each of playing, jumbo and preview: p99 at or under the Row budget (`budget-row`, 2 ms a
//!   tick);
//! - the emoji's own share (the playing, and the jumbo, median less the control median) at or
//!   under 1 ms.
//!
//! **Reported:** the warm-ups (their frames also pay the rasterising, which the app does on the
//! background executor), and the draws that uploaded stills against the same grid redrawn
//! without uploads, each timed by the emoji's own paint, where new art goes to the atlas (the
//! cost of up to 24 new stills in a draw; R1's target for the cap: under 0.1 ms). Headless
//! GPUI draws as soon as art landing tells its view, so a frame here can hold several draws
//! where the app draws once a frame: the caps, and these counts, are a draw's. Run
//! `just bench-emoji` on a quiet machine (not while building).

mod preview;
mod report;
mod stills;

use std::cell::{Cell, RefCell};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, Context, Entity, FocusHandle,
    HeadlessAppContext, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StyleRefinement, Styled as _, Window, canvas, div, px, size,
};
use kizuna_ui_kit::emoji::assets::uploads_so_far;
use kizuna_ui_kit::emoji::{
    Cause, EmojiPicker, EmojiProps, EmojiSize, Playback, animated_emoji, catalog, clock,
    emoji_still,
};
use kizuna_ui_kit::overlay::Slot;
use kizuna_ui_kit::{ActiveTheme as _, focus};

use report::{Draw, Frame, Report, Ticks};

const WIDTH: f32 = 900.0;
const HEIGHT: f32 = 800.0;
const ROWS: usize = 10;
const PER_ROW: usize = 5;
/// Emoji playing (`emoji-max-playing`): one in each of rows 0 to 7, then all the jumbo ones.
const PLAYING: usize = 8;
/// The jumbo rows: two of four.
const JUMBO_ROWS: usize = 2;
const JUMBO_PER_ROW: usize = 4;
/// New stills appearing at once: a picker's grid and then some (24 rows of 9).
const GRID: usize = 216;
const DISPLAY_HZ: u32 = 60;
/// Frames for the art to arrive before anything is measured.
const WARM_UP: usize = 120;
const MEASURED: usize = 600;
/// Frames of the stills phase.
const STILL_FRAMES: usize = 60;
/// At most this many frames for the plays to end between phases.
const SETTLE: usize = 600;

/// A row of emoji at one size, the first of them playing (`playbacks`, one each).
struct Row {
    texts: Vec<SharedString>,
    size: EmojiSize,
    playbacks: Vec<Playback>,
}

impl Render for Row {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gap = cx.theme().space.s2;
        let mut row = div().flex().gap(gap);
        for (i, text) in self.texts.iter().enumerate() {
            let props = EmojiProps {
                playback: self.playbacks.get(i).cloned(),
                ..EmojiProps::still(self.size)
            };
            row = row.child(animated_emoji(
                ("bench", i),
                text.clone(),
                props,
                window,
                cx,
            ));
        }
        row
    }
}

/// Rows of `per_row` of `texts` at `size`, the first `playing` emoji of each row playing.
fn make_rows(
    texts: &[SharedString],
    per_row: usize,
    size: EmojiSize,
    playing: impl Fn(usize) -> usize,
    cx: &mut App,
) -> Vec<Entity<Row>> {
    texts
        .chunks(per_row)
        .enumerate()
        .map(|(n, chunk)| {
            cx.new(|_| Row {
                texts: chunk.to_vec(),
                size,
                playbacks: (0..playing(n)).map(|_| Playback::new()).collect(),
            })
        })
        .collect()
}

pub struct Host {
    root: FocusHandle,
    rows: Vec<Entity<Row>>,
    jumbo: Vec<Entity<Row>>,
    /// The stills phase's grid (empty outside it).
    grid: Vec<SharedString>,
    slot: Slot<EmojiPicker>,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let cached = |row: &Entity<Row>, size: EmojiSize| {
            let height = size.side(&theme) + theme.space.s2;
            AnyView::from(row.clone()).cached(StyleRefinement::default().h(height).w_full())
        };
        let rows = self.rows.iter().map(|r| cached(r, EmojiSize::Reaction));
        let jumbo = self.jumbo.iter().map(|r| cached(r, EmojiSize::Jumbo));
        let mut grid = div().flex().flex_wrap().gap(theme.space.s1);
        for text in &self.grid {
            grid = grid.child(emoji_still(text.clone(), EmojiSize::Picker, window, cx));
        }
        let body = div()
            .track_focus(&self.root)
            .size_full()
            .bg(theme.colors.bg_app)
            .flex()
            .flex_col()
            .gap(theme.space.s2)
            .child(paint_mark(true))
            .children(rows)
            .children(jumbo)
            .child(grid)
            .child(paint_mark(false));
        focus::window_keys(body).children(self.slot.render())
    }
}

thread_local! {
    /// The draws since the frame began (the bench runs on one thread).
    static DRAWS: RefCell<Vec<Draw>> = const { RefCell::new(Vec::new()) };
    /// When the emoji began painting in the draw under way, and the uploads so far then.
    static PAINTING: Cell<Option<(Instant, (u64, u64))>> = const { Cell::new(None) };
}

/// Marks the start (`first`) or the end of the emoji's paint in a draw: between the two, every
/// row, jumbo row and the grid paints, and new art goes to the atlas. The end records the draw.
fn paint_mark(first: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, (), window, cx| {
            let so_far = uploads_so_far(window, cx);
            if first {
                PAINTING.set(Some((Instant::now(), so_far)));
            } else if let Some((began, before)) = PAINTING.take() {
                let draw = Draw {
                    paint: began.elapsed(),
                    sheets: so_far.0 - before.0,
                    stills: so_far.1 - before.1,
                };
                DRAWS.with_borrow_mut(|draws| draws.push(draw));
            }
        },
    )
    .absolute()
    .size_0()
}

/// `n` emoji in picker order, after the first `skip`, animated ones only if `animated`.
fn emoji(skip: usize, n: usize, animated: bool) -> Vec<SharedString> {
    catalog()
        .all()
        .iter()
        .filter(|e| !animated || e.animated)
        .skip(skip)
        .take(n)
        .map(|e| SharedString::from(e.text.to_string()))
        .collect()
}

fn main() -> ExitCode {
    let text_system = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.update(kizuna_ui_gallery::init);
    let texts = emoji(0, ROWS * PER_ROW, true);
    let window = cx
        .open_window(size(px(WIDTH), px(HEIGHT)), |window, cx| {
            let rows = make_rows(
                &texts,
                PER_ROW,
                EmojiSize::Reaction,
                |n| usize::from(n < PLAYING),
                cx,
            );
            let root = cx.focus_handle();
            window.focus(&root, cx);
            cx.new(|_| Host {
                slot: Slot::new(&root),
                root,
                rows,
                jumbo: Vec::new(),
                grid: Vec::new(),
            })
        })
        .expect("headless window");
    let host = cx.update(|cx| window.entity(cx)).expect("host");
    let rows = cx.update(|cx| host.read(cx).rows.clone());
    let budget = cx.update(|cx| cx.theme().motion.budget.row.cpu);
    let window: AnyWindowHandle = window.into();
    // Activation lands on the next turn of the executor.
    cx.update_window(window, |_, window, _| window.activate_window())
        .expect("window");
    cx.run_until_parked();
    let (open, scale) = cx
        .update_window(window, |_, window, cx| {
            (clock::open(window, cx), window.scale_factor())
        })
        .expect("window");
    if !open {
        eprintln!("bench-emoji: the clock can't run here (window inactive, or motion off)");
        return ExitCode::FAILURE;
    }
    println!(
        "bench-emoji: {} emoji, {PLAYING} playing, scale {scale}",
        texts.len()
    );
    let started = Instant::now();
    let mut report = Report {
        budget,
        ..Report::default()
    };

    // Every rest frame and, playing, every sheet lands; then the plays end before the control.
    progress(started, "warm-up");
    report.warm_up = (0..WARM_UP)
        .map(|_| frame(&mut cx, window, |cx| keep_playing(&rows[..PLAYING], cx)))
        .collect();
    settle(&mut cx, window);
    progress(started, "control");
    report.control = (0..MEASURED)
        .filter_map(|n| {
            let notify = n % 2 == 0;
            let f = frame(&mut cx, window, |cx| {
                if notify {
                    for row in &rows[..PLAYING] {
                        row.update(cx, |_, cx| cx.notify());
                    }
                }
            });
            notify.then_some(f.whole)
        })
        .collect();
    progress(started, "playing");
    report.playing = play(&mut cx, window, &rows);

    // The stills: a grid of new ones at once, then the same grid redrawn.
    progress(started, "stills");
    (report.stills, report.redrawn) = stills::run(&mut cx, window, &host);

    // Jumbo: the grid goes, the reaction plays end, then two rows of four jumbo emoji play.
    let big = emoji(ROWS * PER_ROW, JUMBO_ROWS * JUMBO_PER_ROW, true);
    cx.update(|cx| {
        host.update(cx, |h, cx| {
            h.grid.clear();
            cx.notify();
        })
    });
    progress(started, "settle");
    settle(&mut cx, window);
    let jumbo = cx.update(|cx| {
        let jumbo = make_rows(&big, JUMBO_PER_ROW, EmojiSize::Jumbo, |_| JUMBO_PER_ROW, cx);
        host.update(cx, |h, cx| {
            h.jumbo.clone_from(&jumbo);
            cx.notify();
        });
        jumbo
    });
    progress(started, "jumbo warm-up");
    report.jumbo_warm_up = (0..WARM_UP)
        .map(|_| frame(&mut cx, window, |cx| keep_playing(&jumbo, cx)))
        .collect();
    progress(started, "jumbo");
    report.jumbo = play(&mut cx, window, &jumbo);

    // The picker's preview, over the reaction rows.
    cx.update(|cx| {
        host.update(cx, |h, cx| {
            h.jumbo.clear();
            cx.notify();
        })
    });
    progress(started, "settle");
    settle(&mut cx, window);
    progress(started, "preview");
    report.preview = preview::run(&mut cx, window, &host);
    progress(started, "done");
    report.print()
}

/// Where the bench is, on stderr (a run takes minutes: each frame is read back from the GPU).
fn progress(started: Instant, phase: &str) {
    eprintln!(
        "bench-emoji: {:>6.1} s  {phase}",
        started.elapsed().as_secs_f64()
    );
}

/// [`MEASURED`] frames with every playback of `rows` playing, asked again as each ends; the
/// frames the clock ticked into (30 fps on a 60 Hz display) are a tick's cost.
fn play(cx: &mut HeadlessAppContext, window: AnyWindowHandle, rows: &[Entity<Row>]) -> Ticks {
    let mut frames = Vec::new();
    let mut sheets = 0;
    for _ in 0..MEASURED {
        let before = ticks(cx, window);
        let f = frame(cx, window, |cx| keep_playing(rows, cx));
        sheets += f.sheets;
        if ticks(cx, window) != before {
            frames.push(f.whole);
        }
    }
    let held = cx
        .update_window(window, |_, window, cx| clock::playing(window, cx))
        .expect("window");
    Ticks {
        frames,
        held,
        sheets,
    }
}

/// Frames until nothing plays (at most [`SETTLE`]).
fn settle(cx: &mut HeadlessAppContext, window: AnyWindowHandle) {
    for _ in 0..SETTLE {
        frame(cx, window, |_| {});
        let playing = cx
            .update_window(window, |_, window, cx| clock::playing(window, cx))
            .expect("window");
        if playing == 0 {
            return;
        }
    }
}

/// Asks every playback of `rows` that isn't playing to play again, as the moment it was added.
fn keep_playing(rows: &[Entity<Row>], cx: &mut App) {
    let now = clock::now(cx);
    for row in rows {
        let idle: Vec<Playback> = row
            .read(cx)
            .playbacks
            .iter()
            .filter(|p| !p.is_playing())
            .cloned()
            .collect();
        if !idle.is_empty() {
            for p in &idle {
                p.play(Cause::Mine, now);
            }
            row.update(cx, |_, cx| cx.notify());
        }
    }
}

fn ticks(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> u64 {
    cx.update_window(window, |_, window, cx| clock::ticks(window, cx))
        .expect("window")
}

/// One display frame: the clock moves on, timers fire (the emoji clock's tick notifies its
/// views), `before` runs, then the frame is drawn. Returns the whole frame's time on this
/// thread, the art uploaded in it, and its draws (its own, and those headless GPUI made as
/// soon as a view was told to draw again).
fn frame(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    before: impl FnOnce(&mut App),
) -> Frame {
    let began = Instant::now();
    let so_far = |cx: &mut HeadlessAppContext| {
        cx.update_window(window, |_, window, cx| uploads_so_far(window, cx))
            .expect("window")
    };
    let first = so_far(cx);
    DRAWS.take();
    cx.advance_clock(Duration::from_secs(1) / DISPLAY_HZ);
    cx.run_until_parked();
    cx.update(before);
    let whole = cx
        .update_window(window, |_, window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
            let whole = began.elapsed();
            window.render_to_image().expect("GPU frame");
            whole
        })
        .expect("window");
    cx.run_until_parked();
    let last = so_far(cx);
    Frame {
        whole,
        sheets: last.0 - first.0,
        stills: last.1 - first.1,
        draws: DRAWS.take(),
    }
}
