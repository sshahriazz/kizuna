//! The emoji clock (docs/04 §8.8.3 "One clock", §8.8.6, §8.8.7 item 3): one timer per window
//! at `emoji-fps`, running only while some emoji is playing and was painted. Each tick redraws
//! only the leaf views that painted a playing emoji since the last one: never the list, never
//! the window. It runs only while the window is visible and focused and neither reduce motion
//! nor the Animate emoji switch says no; when it pauses, every playing emoji is drawn at its
//! rest frame, and a play cut off is dropped.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{App, EntityId, Global, Subscription, Task, Window, WindowId};

use super::places::{Admit, Places, Rules};
use super::play::{Frame, Playback};
use crate::ActiveTheme as _;

/// One window's clock.
#[derive(Default)]
struct WindowClock {
    places: Places,
    /// The playbacks holding a place, so one displaced is cut at once (not when its view is
    /// next drawn).
    playbacks: HashMap<u64, Playback>,
    /// Leaf views that painted a playing emoji since the last tick.
    painted: Vec<EntityId>,
    tick: u64,
    timer: Option<Task<()>>,
    /// Redraws the window when it is hidden or shown, so a pause shows the rest frames.
    _visibility: Option<Subscription>,
}

/// The emoji clock of every window, and the Animate emoji switch.
pub struct EmojiClock {
    windows: HashMap<WindowId, WindowClock>,
    /// The Animate emoji switch (Settings → Accessibility, on by default). Until its
    /// `Preferences` field exists (contract-first) the app never turns it off.
    animate: bool,
    /// Forgets a window's clock when the window closes.
    _closed: Option<Subscription>,
}

impl Default for EmojiClock {
    fn default() -> Self {
        Self {
            windows: HashMap::new(),
            animate: true,
            _closed: None,
        }
    }
}

impl Global for EmojiClock {}

/// Sets the Animate emoji switch: off, nothing plays and the clock never starts (the pop and
/// the burst still play unless reduce motion is on).
pub fn set_animate(on: bool, cx: &mut App) {
    cx.default_global::<EmojiClock>().animate = on;
    cx.refresh_windows();
}

/// Whether the Animate emoji switch is on.
#[must_use]
pub fn animate(cx: &App) -> bool {
    cx.try_global::<EmojiClock>().is_none_or(|c| c.animate)
}

/// Whether emoji may play in `window` now: `emoji-fps` above zero (tests zero it), the switch
/// on, reduce motion off, the window visible and focused.
#[must_use]
pub fn open(window: &Window, cx: &App) -> bool {
    cx.theme().motion.emoji.fps > 0.0
        && animate(cx)
        && !cx.reduce_motion()
        && window.is_window_active()
        && window.is_visible()
}

/// How many plays hold a place in `window` now (tests, the bench).
#[must_use]
pub fn playing(window: &Window, cx: &App) -> usize {
    let id = window.window_handle().window_id();
    cx.try_global::<EmojiClock>()
        .and_then(|c| c.windows.get(&id))
        .map_or(0, |w| w.places.len())
}

/// Whether `window`'s timer runs now (tests: a still screen has no timer).
#[must_use]
pub fn ticking(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<EmojiClock>()
        .and_then(|c| c.windows.get(&id))
        .is_some_and(|w| w.timer.is_some())
}

/// What a playing emoji's leaf view paints this frame. `cells` is its sprite sheet's length,
/// or `None` while the sheet is on its way (or it has none): it then shows its still, and a
/// play asked for keeps waiting a little. `visible`: its bounds meet the content mask.
pub(crate) fn step(
    playback: &Playback,
    cells: Option<u32>,
    visible: bool,
    window: &mut Window,
    cx: &mut App,
) -> Frame {
    let view = window.current_view();
    playback.drawn_by(view);
    let id = window.window_handle().window_id();
    if !open(window, cx) {
        // Paused: at rest, a play dropped, a hover loop to start afresh on resuming.
        playback.pause();
        if let Some(w) = window_clock(id, cx) {
            w.places.release(playback.id());
        }
        return Frame::Rest;
    }
    if !visible {
        return Frame::Rest;
    }
    let (fps, hover_max, ask_max, rules) = {
        let m = &cx.theme().motion;
        let rules = Rules {
            cap: m.emoji.max_playing as usize,
            calm: m.rules.arrival_tint_quiet,
        };
        (m.emoji.fps, m.emoji.hover_max, m.emoji.ask_max, rules)
    };
    let now = cx.background_executor().now();
    let mut displaced = None;
    let frame = {
        let clock = cx.default_global::<EmojiClock>();
        let w = clock.windows.entry(id).or_default();
        let tick = w.tick;
        if playback.is_playing() && !w.places.holds(playback.id()) {
            // Its place was taken, or it wasn't painted for a tick: dropped.
            playback.cut();
            Frame::Rest
        } else if let Some(cells) = cells {
            if let Some((cause, mode)) = playback.wants(now, ask_max) {
                match w.places.admit(playback.id(), cause, view, now, rules, tick) {
                    Admit::Yes => {
                        w.playbacks.insert(playback.id(), playback.clone());
                        playback.start(cause, mode, now);
                    }
                    Admit::Displaced { id, view: cut } => {
                        if let Some(gone) = w.playbacks.remove(&id) {
                            gone.cut();
                        }
                        displaced = Some(cut);
                        w.playbacks.insert(playback.id(), playback.clone());
                        playback.start(cause, mode, now);
                    }
                    Admit::No => playback.refuse(),
                }
            }
            let (frame, more) = playback.sample(now, cells, fps, hover_max);
            if more {
                w.places.seen(playback.id(), tick);
                if !w.painted.contains(&view) {
                    w.painted.push(view);
                }
            } else {
                w.places.release(playback.id());
                w.playbacks.remove(&playback.id());
            }
            frame
        } else {
            // Its art is on its way: a play asked for waits (within its life), at rest.
            let _ = playback.wants(now, ask_max);
            Frame::Rest
        }
    };
    if let Some(cut) = displaced {
        cx.notify(cut);
    }
    let needs_timer = {
        let w = cx.global_mut::<EmojiClock>().windows.entry(id).or_default();
        !w.places.is_empty() && w.timer.is_none()
    };
    if needs_timer {
        start(window, fps, cx);
    }
    frame
}

/// The clock of window `id`, if the clock has run there.
fn window_clock(id: WindowId, cx: &mut App) -> Option<&mut WindowClock> {
    if !cx.has_global::<EmojiClock>() {
        return None;
    }
    cx.global_mut::<EmojiClock>().windows.get_mut(&id)
}

/// Starts `window`'s timer at `fps`.
fn start(window: &mut Window, fps: f32, cx: &mut App) {
    let period = Duration::from_secs_f32(1.0 / fps);
    let id = window.window_handle().window_id();
    let task = window.spawn(cx, async move |cx| {
        loop {
            cx.background_executor().timer(period).await;
            let more = cx.update(tick).unwrap_or(false);
            if !more {
                break;
            }
        }
    });
    let visibility = window.observe_window_visibility(|_, window, _| window.refresh());
    let unwatched = cx.default_global::<EmojiClock>()._closed.is_none();
    if unwatched {
        let closed = cx.on_window_closed(|cx, id| {
            let known = cx
                .try_global::<EmojiClock>()
                .is_some_and(|c| c.windows.contains_key(&id));
            if known {
                cx.global_mut::<EmojiClock>().windows.remove(&id);
            }
            super::assets::forget_window(id, cx);
        });
        cx.global_mut::<EmojiClock>()._closed = Some(closed);
    }
    let w = cx
        .default_global::<EmojiClock>()
        .windows
        .entry(id)
        .or_default();
    w.timer = Some(task);
    if w._visibility.is_none() {
        w._visibility = Some(visibility);
    }
}

/// One tick of `window`'s clock: frees the places of plays not painted since the last tick
/// (cut, so a row coming back doesn't replay), redraws the views that painted a playing emoji,
/// and stops when nothing plays, or when the clock can't run: every play is then paused (at
/// rest; a hover loop starts afresh when the window is uncovered) and every view is drawn at
/// rest. Returns whether to keep ticking.
fn tick(window: &mut Window, cx: &mut App) -> bool {
    let id = window.window_handle().window_id();
    let running = open(window, cx);
    let (views, more, dropped) = {
        let Some(w) = window_clock(id, cx) else {
            return false;
        };
        w.tick += 1;
        let mut views = std::mem::take(&mut w.painted);
        if running {
            views.extend(w.places.sweep(w.tick));
        } else {
            views.extend(w.places.clear());
        }
        let gone: Vec<u64> = w
            .playbacks
            .keys()
            .filter(|p| !w.places.holds(**p))
            .copied()
            .collect();
        let dropped: Vec<Playback> = gone.iter().filter_map(|p| w.playbacks.remove(p)).collect();
        let more = running && !w.places.is_empty();
        if !more {
            w.timer = None;
        }
        (views, more, dropped)
    };
    for playback in dropped {
        if running {
            playback.cut();
        } else {
            playback.pause();
        }
    }
    let mut seen: Vec<EntityId> = Vec::with_capacity(views.len());
    for view in views {
        if !seen.contains(&view) {
            seen.push(view);
            cx.notify(view);
        }
    }
    more
}

/// When the clock last ticked in `window`, for tests and the Gallery: the tick count.
#[must_use]
pub fn ticks(window: &Window, cx: &App) -> u64 {
    let id = window.window_handle().window_id();
    cx.try_global::<EmojiClock>()
        .and_then(|c| c.windows.get(&id))
        .map_or(0, |w| w.tick)
}

/// The instant the clock reads (GPUI's), for callers asking a play at a moment.
#[must_use]
pub fn now(cx: &App) -> Instant {
    cx.background_executor().now()
}
