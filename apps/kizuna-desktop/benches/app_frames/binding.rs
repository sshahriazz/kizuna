//! C16's binding against the alternative it was chosen over (ADR 038, plan step C2.2): one small
//! entity per topic ([`Watch`] through [`observe_topic`], what the app uses) against every view
//! subscribing to the session's events and keeping those of its own topic (events filtered by
//! topic; the session still emits a [`SessionEvent`] per changed topic, so both run on the same
//! session).
//!
//! A window of `n` cached views, each showing one topic: one the connection's round trip, the
//! others a channel's messages each. The round trip moves [`UPDATES`] times; each time the
//! session polls and publishes, the views it wakes run, and the window draws. Measured apart:
//! the update (the poll, the publish and every view woken: where the two differ) and the frame
//! (the update, then the draw). Counted: views woken per update, and views redrawn (both must
//! redraw the round trip's view alone). `n` is the shell's regions today (8), a window whose
//! rows each observe a topic (64), and many more (512). Reported, not judged.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, AppContext as _, Context, Entity, HeadlessAppContext, IntoElement,
    ParentElement as _, Render, SharedString, StyleRefinement, Styled as _, Subscription, Window,
    div, px, size,
};
use kizuna_session::{
    ChannelId, Observed, RenderCounts, Session, SessionEvent, Topic, observe_topic, rendered,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::a11y;

use crate::drive::{self, DISPLAY_FRAME};
use crate::world::{self, HEIGHT, WIDTH};

/// Round trips measured per run.
pub const UPDATES: usize = 200;
/// Views in the window, per run.
pub const SIZES: [usize; 3] = [8, 64, 512];
/// The round trip's view, and every other, in the render counts.
pub const SHOWS_RTT: &str = "probe:rtt";
const SHOWS_CHANNEL: &str = "probe:channel";
/// A view's cell: 12 across a 1200-wide window, 512 of them within its height.
const CELL_WIDTH: f32 = 96.0;
const CELL_HEIGHT: f32 = 16.0;
/// Frames drawn before measuring: the session's first commands answered.
const SETTLE_FRAMES: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    /// One entity per topic: only the views of a changed topic wake (C16, the app's).
    Watch,
    /// Every view hears every event and keeps its topic's.
    Filtered,
}

impl Binding {
    pub fn name(self) -> &'static str {
        match self {
            Self::Watch => "one entity per topic",
            Self::Filtered => "events filtered by topic",
        }
    }
}

/// The topic an event is about, for the views filtering them.
fn topic_of(event: &SessionEvent) -> Option<Topic> {
    Some(match event {
        SessionEvent::Status(_) => Topic::Connection,
        SessionEvent::Messages { channel, .. } => Topic::Messages(*channel),
        SessionEvent::ChannelHead { channel } => Topic::Head(*channel),
        SessionEvent::Channels { workspace } => Topic::Channels(*workspace),
        SessionEvent::Workspaces => Topic::Workspaces,
        SessionEvent::Subscriptions => Topic::Subscriptions,
        SessionEvent::Outbox => Topic::Outbox,
        SessionEvent::Account => Topic::Account,
        SessionEvent::People => Topic::People,
        SessionEvent::Layout => Topic::Layout,
        _ => return None,
    })
}

/// A view showing one topic.
struct Probe {
    session: Entity<Session>,
    topic: Topic,
    /// The round trip shown (the connection's view).
    rtt: Option<Duration>,
    /// How it hears its topic, held: its topic's watch, or its subscription to every event.
    _watch: Option<Observed>,
    _events: Option<Subscription>,
}

impl Probe {
    fn new(
        session: &Entity<Session>,
        topic: Topic,
        binding: Binding,
        wakes: &Rc<Cell<u64>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let wakes = Rc::clone(wakes);
        let (watch, events) = match binding {
            Binding::Watch => {
                let watch = observe_topic(session, topic, cx, move |p, _, cx| {
                    wakes.set(wakes.get() + 1);
                    p.heard(cx);
                });
                (Some(watch), None)
            }
            Binding::Filtered => {
                let events =
                    cx.subscribe(session, move |p: &mut Self, _, event: &SessionEvent, cx| {
                        wakes.set(wakes.get() + 1);
                        if topic_of(event) == Some(p.topic) {
                            p.heard(cx);
                        }
                    });
                (None, Some(events))
            }
        };
        let mut probe = Self {
            session: session.clone(),
            topic,
            rtt: None,
            _watch: watch,
            _events: events,
        };
        probe.rtt = probe.round_trip(cx);
        probe
    }

    fn round_trip(&self, cx: &Context<Self>) -> Option<Duration> {
        match (self.topic, self.session.read(cx).status()) {
            (Topic::Connection, kizuna_session::Status::Connected { rtt }) => Some(rtt),
            _ => None,
        }
    }

    /// Its topic changed: it redraws if what it shows did.
    fn heard(&mut self, cx: &mut Context<Self>) {
        if self.topic != Topic::Connection {
            cx.notify();
            return;
        }
        let rtt = self.round_trip(cx);
        if rtt != self.rtt {
            self.rtt = rtt;
            cx.notify();
        }
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words: SharedString = if self.topic == Topic::Connection {
            rendered(SHOWS_RTT, cx);
            format!("{} ms", self.rtt.unwrap_or_default().as_millis()).into()
        } else {
            rendered(SHOWS_CHANNEL, cx);
            "#channel".into()
        };
        div().child(words)
    }
}

/// The window: `n` probes, each cached.
struct Probes {
    probes: Vec<Entity<Probe>>,
}

impl Probes {
    fn new(
        session: &Entity<Session>,
        n: usize,
        binding: Binding,
        wakes: &Rc<Cell<u64>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let probes = (0..n)
            .map(|i| {
                let topic = if i == 0 {
                    Topic::Connection
                } else {
                    let mut bytes = [0; 16];
                    bytes[..8].copy_from_slice(&(i as u64).to_be_bytes());
                    Topic::Messages(ChannelId::from_bytes(bytes))
                };
                cx.new(|cx| Probe::new(session, topic, binding, wakes, cx))
            })
            .collect();
        Self { probes }
    }
}

impl Render for Probes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = &cx.theme().colors;
        div()
            .size_full()
            .flex()
            .flex_wrap()
            .bg(colors.bg_app)
            .text_color(colors.text_primary)
            .children(self.probes.iter().map(|probe| {
                let cell = StyleRefinement::default()
                    .w(px(CELL_WIDTH))
                    .h(px(CELL_HEIGHT));
                a11y::cached(probe.clone(), cell, window)
            }))
    }
}

/// One binding with `n` views.
pub struct Run {
    pub binding: Binding,
    pub n: usize,
    /// The poll, the publish and the views woken.
    pub update: Vec<Duration>,
    /// The update, then the draw.
    pub frame: Vec<Duration>,
    /// Views woken over the run (callbacks run).
    pub woken: u64,
    /// Views redrawn over the run, by name.
    pub redrawn: BTreeMap<&'static str, u64>,
}

/// Each binding at each size, the sizes in turn.
pub fn compare() -> Vec<Run> {
    SIZES
        .into_iter()
        .flat_map(|n| [Binding::Watch, Binding::Filtered].map(|binding| run(binding, n)))
        .collect()
}

fn run(binding: Binding, n: usize) -> Run {
    let mut cx: HeadlessAppContext = world::headless();
    let counts = cx.update(RenderCounts::install);
    let (session, rtt) = world::session(&mut cx, 0);
    let wakes = Rc::new(Cell::new(0));
    let window = {
        let (session, wakes) = (session.clone(), Rc::clone(&wakes));
        cx.open_window(size(px(WIDTH), px(HEIGHT)), move |_, cx| {
            cx.new(|cx| Probes::new(&session, n, binding, &wakes, cx))
        })
        .expect("headless window")
    };
    let window: AnyWindowHandle = window.into();
    drive::settle(&mut cx, window, SETTLE_FRAMES);

    let before = counts.snapshot();
    wakes.set(0);
    let (mut update, mut frame) = (Vec::new(), Vec::new());
    for i in 0..UPDATES {
        cx.advance_clock(DISPLAY_FRAME);
        cx.run_until_parked();
        let start = Instant::now();
        cx.update_window(window, |_, _, cx| {
            rtt.set(20 + (i as u64 % 40));
            session.update(cx, |s, cx| s.retry_now(cx));
        })
        .expect("window");
        update.push(start.elapsed());
        let drawn = cx
            .update_window(window, |_, window, cx| {
                window.draw(cx).clear(cx);
                start.elapsed()
            })
            .expect("window");
        frame.push(drawn);
    }
    Run {
        binding,
        n,
        update,
        frame,
        woken: wakes.get(),
        redrawn: counts.since(&before),
    }
}
