//! One frame as a display drives it: time moves on a display frame and what fell due runs
//! (replies, timers; not measured), then the frame's callbacks (motion), the input, and the draw
//! (measured: the frame's work on the UI thread), then the GPU's picture and the copy back
//! (reported).
//!
//! The input and the draw are two updates, as in the app: what the input notified (a topic's
//! watch, its views' models) runs as the first ends, and the draw then finds the views that show
//! the change dirty and reuses every other cached view.

use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, HeadlessAppContext, Keystroke, Modifiers, MouseMoveEvent, PlatformInput,
    ScrollDelta, ScrollEvent, point, px,
};
use kizuna_desktop::shell::Place;
use kizuna_session::ChannelId;
use kizuna_ui_kit::shell::{ToggleRightPanel, ToggleSidebar};

use crate::world::{HEIGHT, WIDTH, World};

/// One display frame at 60 Hz.
pub const DISPLAY_FRAME: Duration = Duration::from_millis(16);

/// What happens in a frame.
#[derive(Debug, Clone, Copy)]
pub enum Input {
    /// The connection's round trip moves to this many ms; the session polls and hears it (the
    /// poll a live connection's news runs).
    Rtt(u64),
    /// The pointer moves here (hover states).
    Pointer(f32, f32),
    /// The sidebar opens this channel.
    Open(ChannelId),
    /// ⌘⇧D (the sidebar) or ⌘. (the right panel).
    Toggle(Panel),
    /// A character typed where focus is (the composer, in the typing phase).
    Key(char),
    /// The wheel over the message list moves it this many px (up: older messages).
    Wheel(f32),
    /// Nothing new: what is animating moves on.
    Tick,
    /// A full redraw, every cached view bypassed: the frame GPUI draws after a click, a focus
    /// change or a resize (`window.refresh()`).
    Redraw,
}

#[derive(Debug, Clone, Copy)]
pub enum Panel {
    Sidebar,
    Right,
}

/// What one frame cost.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    /// The input, what it notified, layout, shaping and paint (judged).
    pub work: Duration,
    /// The GPU's picture and the copy back (reported).
    pub gpu: Duration,
}

/// Lets the display run `frames` frames, nothing measured: animations finish, replies land.
pub fn settle(cx: &mut HeadlessAppContext, window: AnyWindowHandle, frames: usize) {
    for _ in 0..frames {
        cx.advance_clock(DISPLAY_FRAME);
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.simulate_next_frame(cx);
        })
        .expect("window");
        cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx))
            .expect("window");
    }
    cx.run_until_parked();
}

impl World {
    /// One frame with `input`.
    pub fn frame(&mut self, input: Input) -> Frame {
        self.cx.advance_clock(DISPLAY_FRAME);
        self.cx.run_until_parked();
        let (session, rtt, shell) = (self.session.clone(), self.rtt.clone(), self.shell.clone());
        let start = Instant::now();
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.simulate_next_frame(cx);
                match input {
                    Input::Rtt(ms) => {
                        rtt.set(ms);
                        session.update(cx, |s, cx| s.retry_now(cx));
                    }
                    Input::Pointer(x, y) => {
                        window.dispatch_event(
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position: point(px(x), px(y)),
                                pressed_button: None,
                                modifiers: Modifiers::default(),
                            }),
                            cx,
                        );
                    }
                    Input::Open(channel) => {
                        let nav = shell.read(cx).nav().clone();
                        nav.update(cx, |nav, cx| nav.open(Place::Channel(channel), cx));
                    }
                    Input::Toggle(Panel::Sidebar) => {
                        window.dispatch_action(Box::new(ToggleSidebar), cx);
                    }
                    Input::Toggle(Panel::Right) => {
                        window.dispatch_action(Box::new(ToggleRightPanel), cx);
                    }
                    Input::Key(c) => {
                        let key = if c == ' ' {
                            "space".into()
                        } else {
                            c.to_string()
                        };
                        window.dispatch_keystroke(
                            Keystroke {
                                modifiers: Modifiers::default(),
                                key,
                                key_char: Some(c.to_string()),
                            },
                            cx,
                        );
                    }
                    Input::Wheel(dy) => {
                        window.dispatch_event(
                            PlatformInput::Scroll(ScrollEvent {
                                position: point(px(WIDTH * 0.6), px(HEIGHT * 0.5)),
                                delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
                                ..Default::default()
                            }),
                            cx,
                        );
                    }
                    Input::Tick => {}
                    Input::Redraw => window.refresh(),
                }
            })
            .expect("window");
        let work = self
            .cx
            .update_window(self.window, |_, window, cx| {
                window.draw(cx).clear(cx);
                start.elapsed()
            })
            .expect("window");
        let gpu = Instant::now();
        self.cx
            .update_window(self.window, |_, window, _| {
                window.render_to_image().map(drop)
            })
            .expect("window")
            .expect("GPU frame");
        Frame {
            work,
            gpu: gpu.elapsed(),
        }
    }

    /// Pixels that differ between this frame drawn as it is (cached views reused) and drawn
    /// again from scratch: a view that missed a change would differ here (v1's check). First
    /// the frame is drawn with cached views until two pictures in a row match (a list that
    /// lays rows out a frame late settles so, and isn't the cache's fault), at most
    /// [`SETTLE_DRAWS`]; then the settled picture is compared with one full redraw.
    pub fn stale_pixels(&mut self) -> Stale {
        let mut picture = |refresh: bool| {
            self.cx
                .update_window(self.window, |_, window, cx| {
                    if refresh {
                        window.refresh();
                    }
                    window.draw(cx).clear(cx);
                    window.render_to_image().expect("GPU frame")
                })
                .expect("window")
        };
        let mut last = picture(false);
        let mut draws = 1;
        let mut settled = false;
        while draws < SETTLE_DRAWS {
            let next = picture(false);
            draws += 1;
            let same = differing(last.pixels(), next.pixels()) == 0;
            last = next;
            if same {
                settled = true;
                break;
            }
        }
        let fresh = picture(true);
        Stale {
            draws,
            settled,
            stale: differing(last.pixels(), fresh.pixels()),
        }
    }

    /// Lets the display run `frames` frames, nothing measured.
    pub fn settle(&mut self, frames: usize) {
        settle(&mut self.cx, self.window, frames);
    }
}

/// The most cached draws [`World::stale_pixels`] waits for the frame to settle.
pub const SETTLE_DRAWS: usize = 5;

/// [`World::stale_pixels`]'s findings.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stale {
    /// Cached draws it took until two in a row matched (2: settled at once).
    pub draws: usize,
    /// Two in a row matched within [`SETTLE_DRAWS`].
    pub settled: bool,
    /// Pixels a full redraw then changed: a cached view drawn from old state.
    pub stale: usize,
}

/// How many of two pictures' pixels differ.
fn differing<P: PartialEq>(a: impl Iterator<Item = P>, b: impl Iterator<Item = P>) -> usize {
    a.zip(b).filter(|(a, b)| a != b).count()
}
