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
//!   (each frame of the animation).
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
    MouseMoveEvent, PlatformInput, point, px, size,
};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Route;

const BUDGET: Duration = Duration::from_millis(16);
const WARM_UP: usize = 5;
const WIDTH: f32 = 1200.0;
const HEIGHT: f32 = 760.0;
const CHANNELS: [&str; 4] = ["general", "design", "dev-ops", "random"];

#[derive(Clone, Copy)]
enum Input {
    Type(char),
    Pointer(f32, f32),
    Open(&'static str),
    /// Show or hide the sidebar (`true`) or the right panel.
    Toggle(bool),
    /// 16 ms pass (an animation frame).
    Tick,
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
                Some(Input::Tick) => window.refresh(),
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
