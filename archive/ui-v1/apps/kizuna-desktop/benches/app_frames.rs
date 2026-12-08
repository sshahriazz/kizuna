//! Frame-time bench for the whole app window: the shell with its rail,
//! sidebar, channel header, message list and composer, drawn with the
//! platform's text shaping and GPU renderer, headless (no window opens, so it
//! is safe to run while you work).
//!
//! What it does, one frame per step:
//! - **typing:** 200 characters into the composer (the most common frame);
//! - **pointer:** the pointer moving down the sidebar and over the messages
//!   (hover states);
//! - **switching:** opening channels in turn;
//! - **panels:** the sidebar, then the right panel, closing and opening
//!   (each frame of the animation);
//! - **redraw:** full redraws, every cached view bypassed (the frame GPUI
//!   draws after any click, focus change or resize: `window.refresh()`),
//!   on the shell as the other phases leave it;
//! - **history** (slice 6.2): a real channel (the simulated server as the
//!   server) with 100,000 messages, scrolled up with the wheel through
//!   several pages of history as they load. Each frame is the wheel, the
//!   layout and paint, and the page work (the session taking a page, the
//!   list's rows following it), all judged.
//!
//! **Checked:** after each phase, the frame with cached views reused is
//! pixel for pixel the frame drawn from scratch.
//!
//! **Judged:** each frame's work on the UI thread (input, layout, shaping,
//! paint). Fails if any frame after warm-up takes longer than 16 ms.
//! **Reported:** median, p90, p99 and max per phase, to compare a change
//! before and after (`just bench-app`). Run on a quiet machine.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, AppContext as _, Entity, HeadlessAppContext, Keystroke, Modifiers,
    MouseMoveEvent, PlatformInput, ScrollDelta, ScrollEvent, point, px, size,
};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::{Route, ShellView};
use kizuna_session::{MockBackend, WorkspaceKind};

const BUDGET: Duration = Duration::from_millis(16);
const WARM_UP: usize = 5;
const WIDTH: f32 = 1200.0;
const HEIGHT: f32 = 760.0;
const CHANNELS: [&str; 4] = ["general", "design", "dev-ops", "random"];
/// Messages in the real channel scrolled through.
const HISTORY: u64 = 100_000;
/// Wheel steps up, and how far each goes.
const WHEEL_STEPS: usize = 600;
const WHEEL_PX: f32 = 120.0;
/// Pages loaded above the newest by the end, at the least.
const PAGES_UP: u64 = 4;

#[derive(Clone, Copy)]
enum Input {
    Type(char),
    Pointer(f32, f32),
    Open(&'static str),
    /// Show or hide the sidebar (`true`) or the right panel.
    Toggle(bool),
    /// 16 ms pass (an animation frame).
    Tick,
    /// A full redraw: every cached view draws again.
    Redraw,
}

fn main() -> ExitCode {
    let text_system = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.update(kizuna_desktop::init);
    let view: gpui::WindowHandle<AppView> = cx
        .open_window(size(px(WIDTH), px(HEIGHT)), |window, cx| {
            cx.new(|cx| AppView::new(None, true, window, cx))
        })
        .expect("headless window");
    cx.advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    let window: AnyWindowHandle = view.into();
    let app: Entity<AppView> = cx.update(|cx| view.entity(cx)).expect("app view");

    // Focus the composer, as after clicking into it.
    let _ = cx.update_window(window, |_, window, cx| {
        let shell = app.read(cx).shell_view().expect("the shell is showing");
        let composer = shell.read(cx).pane().read(cx).composer().clone();
        let handle = { composer.read(cx).focus_handle().clone() };
        window.focus(&handle, cx);
    });
    cx.run_until_parked();

    let mut phases: Vec<(&str, Vec<Input>)> = Vec::new();
    let text = "The new rail spacing looks right to me; ship it after lunch. ";
    phases.push((
        "typing",
        text.chars().cycle().take(200).map(Input::Type).collect(),
    ));
    let mut pointer = Vec::new();
    for i in 0..120 {
        // Down the sidebar, then across the messages.
        pointer.push(Input::Pointer(150.0, 80.0 + i as f32 * 5.0));
    }
    for i in 0..120 {
        pointer.push(Input::Pointer(700.0, 100.0 + i as f32 * 4.0));
    }
    phases.push(("pointer", pointer));
    phases.push((
        "switching",
        CHANNELS
            .iter()
            .cycle()
            .take(40)
            .map(|c| Input::Open(c))
            .collect(),
    ));

    // The sidebar and the right panel closing and opening, frame by frame.
    let mut panels = Vec::new();
    for sidebar in [true, true, false, false] {
        panels.push(Input::Toggle(sidebar));
        panels.extend(std::iter::repeat_n(Input::Tick, 30));
    }
    phases.push(("panels", panels));
    // Full redraws, as after a click, a focus change or a resize.
    phases.push(("redraw", vec![Input::Redraw; 100]));

    for _ in 0..WARM_UP {
        frame(&mut cx, window, &app, None);
    }
    let mut over = 0;
    for (name, script) in phases {
        let mut work: Vec<Duration> = script
            .into_iter()
            .map(|input| frame(&mut cx, window, &app, Some(input)))
            .collect();
        over += work.iter().filter(|w| **w > BUDGET).count();
        if name == "typing" {
            // The keys must reach the composer, or this phase measures nothing.
            let typed = cx
                .update(|cx| {
                    let shell = app.read(cx).shell_view()?;
                    let composer = shell.read(cx).pane().read(cx).composer().clone();
                    Some(composer.read(cx).editor().plain_text().chars().count())
                })
                .unwrap_or(0);
            assert!(typed >= 150, "only {typed} characters reached the composer");
        }
        // Cached views (rail, sidebar, messages) must show what a full
        // redraw shows: a view that missed a change would differ here.
        let stale = stale_pixels(&mut cx, window);
        assert_eq!(
            stale, 0,
            "after {name}: {stale} pixels differ from a full redraw"
        );
        work.sort();
        let pct = |p: f64| ms(work[((work.len() - 1) as f64 * p) as usize]);
        println!(
            "{name:<10} {:>4} frames · median {:.2} ms · p90 {:.2} ms · p99 {:.2} ms · max {:.2} ms",
            work.len(),
            pct(0.5),
            pct(0.9),
            pct(0.99),
            pct(1.0)
        );
    }
    // And with the pointer resting on a sidebar row, then on the rail.
    for (x, y) in [(150.0, 300.0), (30.0, 60.0)] {
        frame(&mut cx, window, &app, Some(Input::Pointer(x, y)));
        let stale = stale_pixels(&mut cx, window);
        assert_eq!(
            stale, 0,
            "hovering {x},{y}: {stale} pixels differ from a full redraw"
        );
    }
    println!("ok: cached views match a full redraw");
    over += history();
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

/// Pixels that differ between this frame drawn as it is (cached views
/// reused) and drawn again from scratch.
fn stale_pixels(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> usize {
    let mut picture = |refresh: bool| {
        cx.update_window(window, |_, window, cx| {
            if refresh {
                window.refresh();
            }
            window.draw(cx).clear(cx);
            window.render_to_image().expect("GPU frame")
        })
        .expect("window")
    };
    let cached = picture(false);
    let fresh = picture(true);
    cached
        .pixels()
        .zip(fresh.pixels())
        .filter(|(a, b)| a != b)
        .count()
}

/// One frame: the input, then layout and paint (judged), then the GPU
/// picture (not judged), then the deferred work.
fn frame(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    app: &Entity<AppView>,
    input: Option<Input>,
) -> Duration {
    if let Some(Input::Tick) = input {
        cx.advance_clock(Duration::from_millis(16));
    }
    let start = Instant::now();
    let work = cx
        .update_window(window, |_, window, cx| {
            match input {
                Some(Input::Type(ch)) => {
                    let key = if ch == ' ' {
                        "space".to_owned()
                    } else {
                        ch.to_string()
                    };
                    let k = Keystroke {
                        modifiers: Modifiers::default(),
                        key,
                        key_char: Some(ch.to_string()),
                    };
                    window.dispatch_keystroke(k, cx);
                }
                Some(Input::Pointer(x, y)) => {
                    window.dispatch_event(
                        PlatformInput::MouseMove(MouseMoveEvent {
                            position: point(px(x), px(y)),
                            pressed_button: None,
                            modifiers: Modifiers::default(),
                        }),
                        cx,
                    );
                }
                Some(Input::Toggle(sidebar)) => {
                    if let Some(shell) = app.read(cx).shell_view() {
                        shell.update(cx, |s, cx| {
                            if sidebar {
                                s.toggle_sidebar(window, cx);
                            } else {
                                s.toggle_right_panel(window, cx);
                            }
                        });
                    }
                }
                Some(Input::Tick | Input::Redraw) => window.refresh(),
                Some(Input::Open(channel)) => {
                    if let Some(shell) = app.read(cx).shell_view() {
                        shell.update(cx, |s, cx| s.open(Route::Channel(channel), cx));
                    }
                }
                None => window.refresh(),
            }
            window.draw(cx).clear(cx);
            let drawn = start.elapsed();
            window.render_to_image().expect("GPU frame");
            drawn
        })
        .expect("window");
    cx.run_until_parked();
    work
}

/// The history phase, in an app of its own: a real channel of [`HISTORY`]
/// messages scrolled up; frames over budget.
fn history() -> usize {
    let text_system = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let session = cx.update(|cx| {
        kizuna_desktop::init(cx);
        kizuna_session::init_as_server(Box::new(MockBackend::connected().with_history(HISTORY)), cx)
    });
    let view: gpui::WindowHandle<ShellView> = cx
        .open_window(size(px(WIDTH), px(HEIGHT)), |window, cx| {
            cx.new(|cx| ShellView::new(None, window, cx))
        })
        .expect("headless window");
    let window: AnyWindowHandle = view.into();
    // A workspace made on the server opens at #general, whose newest page
    // loads (the 100,000 messages are made then: not judged).
    session.update(&mut cx, |s, cx| {
        s.create_workspace("Bench", WorkspaceKind::Team, cx);
    });
    for _ in 0..10 {
        cx.advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        let _ = cx.update_window(window, |_, window, cx| {
            window.draw(cx).clear(cx);
        });
    }
    let newest = |cx: &mut HeadlessAppContext| {
        cx.update(|cx| {
            let s = session.read(cx);
            let channel = s.messages().open()?.to_owned();
            let all = s.messages().get(&channel);
            Some((all.first()?.seq, all.last()?.seq, all.len()))
        })
    };
    let (_, last, _) = newest(&mut cx).expect("the newest page loaded");
    assert_eq!(last, HISTORY, "the channel's newest");

    let wheel = || {
        PlatformInput::Scroll(ScrollEvent {
            position: point(px(WIDTH * 0.6), px(HEIGHT * 0.5)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(WHEEL_PX))),
            ..ScrollEvent::default()
        })
    };
    let mut work = Vec::with_capacity(WHEEL_STEPS);
    for step in 0..WHEEL_STEPS + WARM_UP {
        let start = Instant::now();
        let _ = cx.update_window(window, |_, window, cx| {
            window.dispatch_event(wheel(), cx);
            window.draw(cx).clear(cx);
        });
        let drawn = start.elapsed();
        let _ = cx.update_window(window, |_, window, _| {
            window.render_to_image().expect("GPU frame");
        });
        // A frame's time passes: a page asked for arrives (the simulated
        // server answers after its round trip) and the list follows.
        cx.advance_clock(Duration::from_millis(16));
        let start = Instant::now();
        cx.run_until_parked();
        let settled = start.elapsed();
        if step >= WARM_UP {
            work.push(drawn + settled);
        }
    }
    let (first, last, loaded) = newest(&mut cx).expect("loaded");
    assert!(
        first <= HISTORY - PAGES_UP * 120,
        "scrolled up only to {first}: the pages didn't load"
    );
    let over = work.iter().filter(|w| **w > BUDGET).count();
    let stale = stale_pixels(&mut cx, window);
    assert_eq!(
        stale, 0,
        "after history: {stale} pixels differ from a full redraw"
    );
    work.sort();
    let pct = |p: f64| ms(work[((work.len() - 1) as f64 * p) as usize]);
    println!(
        "{:<10} {:>4} frames · median {:.2} ms · p90 {:.2} ms · p99 {:.2} ms · max {:.2} ms",
        "history",
        work.len(),
        pct(0.5),
        pct(0.9),
        pct(0.99),
        pct(1.0)
    );
    println!(
        "history    {HISTORY} messages; scrolled up to #{first} ({loaded} loaded, #{first} to #{last})"
    );
    over
}
