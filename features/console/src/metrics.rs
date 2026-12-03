//! Metrics sparklines (§6.3 "System Console"): a tile for each of the
//! server's main numbers (messages a second, p99 latency, connections,
//! error rate, CPU, memory): its value now, how much it changed over the
//! range, and a sparkline. Screen readers hear each tile as a sentence
//! ("Messages per second: 180. Rising from 120 to 180 over the last 5
//! minutes.").
//!
//! The 5-minute range moves with the clock (a point every 10 seconds).
//!
//! **Keys.** The range select (a menu: 5 minutes, 1 hour, 1 day), then the
//! tiles: one tab stop; arrows move between them.

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Focusable, Hsla, InteractiveElement, IntoElement,
    ParentElement, PathBuilder, Pixels, Render, Role, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, canvas, div, point, px,
};
use kizuna_ui_kit::choice::select_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{Elevation, radius, space};
use kizuna_ui_kit::{ActiveTheme, FocusGlow, Theme, TypographyExt, typography};

use crate::live::Live;
use crate::mock::wobble;
use crate::thousands;

/// The time the mock series start from (so "now" is never near zero).
const EPOCH: u64 = 1_000_000;

/// How far back the sparklines look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Range {
    #[default]
    FiveMinutes,
    OneHour,
    OneDay,
}

impl Range {
    pub const ALL: [Self; 3] = [Self::FiveMinutes, Self::OneHour, Self::OneDay];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::FiveMinutes => "5 minutes",
            Self::OneHour => "1 hour",
            Self::OneDay => "1 day",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::FiveMinutes => "5m",
            Self::OneHour => "1h",
            Self::OneDay => "1d",
        }
    }

    /// "the last 5 minutes".
    #[must_use]
    pub fn phrase(self) -> &'static str {
        match self {
            Self::FiveMinutes => "the last 5 minutes",
            Self::OneHour => "the last hour",
            Self::OneDay => "the last day",
        }
    }

    /// (points, seconds between them).
    fn points(self) -> (u64, u64) {
        match self {
            Self::FiveMinutes => (30, 10),
            Self::OneHour => (60, 60),
            Self::OneDay => (48, 1_800),
        }
    }
}

/// A number the console charts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    MessagesPerSecond,
    P99Latency,
    Connections,
    ErrorRate,
    Cpu,
    Memory,
}

impl Metric {
    pub const ALL: [Self; 6] = [
        Self::MessagesPerSecond,
        Self::P99Latency,
        Self::Connections,
        Self::ErrorRate,
        Self::Cpu,
        Self::Memory,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::MessagesPerSecond => "Messages per second",
            Self::P99Latency => "p99 latency",
            Self::Connections => "Connections",
            Self::ErrorRate => "Error rate",
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
        }
    }

    /// (base, swing, period in seconds, noise, salt).
    fn shape(self) -> (f32, f32, u64, f32, u64) {
        match self {
            Self::MessagesPerSecond => (110.0, 80.0, 600, 6.0, 1),
            Self::P99Latency => (70.0, 40.0, 900, 5.0, 2),
            Self::Connections => (1_180.0, 180.0, 21_600, 10.0, 3),
            Self::ErrorRate => (0.05, 0.3, 1_200, 0.02, 4),
            Self::Cpu => (28.0, 30.0, 700, 3.0, 5),
            Self::Memory => (1_080.0, 320.0, 7_200, 8.0, 6),
        }
    }

    /// The value at second `t` (deterministic).
    #[must_use]
    pub fn at(self, t: u64) -> f32 {
        let (base, swing, period, noise, salt) = self.shape();
        let phase = (t % period) as f32 / period as f32;
        let triangle = 1.0 - (2.0 * phase - 1.0).abs();
        let jitter = wobble(t, salt, 1_001) as f32 / 1_000.0 - 0.5;
        (base + swing * triangle + noise * jitter).max(0.0)
    }

    /// "182/s", "84 ms", "1,284", "0.12 %", "42 %", "1.3 GB".
    #[must_use]
    pub fn format(self, v: f32) -> String {
        match self {
            Self::MessagesPerSecond => format!("{}/s", v.round()),
            Self::P99Latency => format!("{} ms", v.round()),
            Self::Connections => thousands(v.round() as u64),
            Self::ErrorRate => format!("{v:.2} %"),
            Self::Cpu => format!("{} %", v.round()),
            Self::Memory => format!("{:.1} GB", v / 1_024.0),
        }
    }

    /// Going up is bad news (latency, errors, load).
    fn up_is_bad(self) -> bool {
        !matches!(self, Self::MessagesPerSecond | Self::Connections)
    }
}

/// A metric's points over a range, oldest first, at clock second `now`.
#[must_use]
pub fn series(metric: Metric, range: Range, now: u64) -> Vec<f32> {
    let (n, step) = range.points();
    // The 5-minute range moves every 10 seconds; the others stand still.
    let end = EPOCH + now / step * step;
    (0..n)
        .map(|i| metric.at(end - (n - 1 - i) * step))
        .collect()
}

/// The sentence a screen reader hears for a tile.
#[must_use]
pub fn describe(metric: Metric, range: Range, points: &[f32]) -> String {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return format!("{}: no data", metric.label());
    };
    let change = if first > 0.0 {
        (last - first) / first
    } else {
        0.0
    };
    let (a, b) = (metric.format(first), metric.format(last));
    let trend = if change.abs() < 0.05 {
        format!("Steady at about {b}")
    } else if change > 0.0 {
        format!("Rising from {a} to {b}")
    } else {
        format!("Falling from {a} to {b}")
    };
    format!("{}: {b}. {trend} over {}.", metric.label(), range.phrase())
}

pub struct Metrics {
    range: Range,
    now: u64,
    tiles: RovingList,
    range_button: FocusHandle,
    range_at: TriggerBounds,
    menu: Slot<ContextMenu>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Metrics {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.tiles.handle(self.tiles.active())
    }
}

impl Metrics {
    pub fn new(live: &Entity<Live>, cx: &mut Context<Self>) -> Self {
        let labels = Metric::ALL
            .iter()
            .map(|m| SharedString::from(m.label()))
            .collect();
        let observed = cx.observe(live, |v, live, cx| {
            let now = live.read(cx).now;
            if now != v.now {
                v.now = now;
                cx.notify();
            }
        });
        Self {
            range: Range::default(),
            now: 0,
            tiles: RovingList::new(labels, false, cx),
            range_button: cx.focus_handle().tab_stop(true),
            range_at: TriggerBounds::default(),
            menu: Slot::default(),
            _subscriptions: vec![observed],
        }
    }

    #[must_use]
    pub fn range(&self) -> Range {
        self.range
    }

    pub fn set_range(&mut self, range: Range, cx: &mut Context<Self>) {
        self.range = range;
        cx.notify();
    }

    /// What a screen reader hears for `metric` now.
    #[must_use]
    pub fn description(&self, metric: Metric) -> String {
        describe(metric, self.range, &series(metric, self.range, self.now))
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    fn open_range(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.range;
        let items = Range::ALL
            .iter()
            .map(|r| MenuItem::new(r.id(), r.label()).checked(*r == current))
            .collect();
        let at = self.range_at.get();
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below("Range", items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            v.menu.close(window, cx);
            if let Some(r) = Range::ALL.into_iter().find(|r| r.id() == id.as_ref()) {
                v.set_range(r, cx);
            }
        });
        self.menu.keep(picked);
    }

    fn tile(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme.colors;
        let metric = Metric::ALL[ix];
        let points = series(metric, self.range, self.now);
        let first = points.first().copied().unwrap_or_default();
        let last = points.last().copied().unwrap_or_default();
        let change = if first > 0.0 {
            (last - first) / first * 100.0
        } else {
            0.0
        };
        let up = change >= 0.0;
        let bad = change.abs() >= 5.0 && up == metric.up_is_bad();
        let change_colour = if bad {
            c.warning_text
        } else {
            c.text_secondary
        };
        let handle = self.tiles.handle(ix);
        focus::name(&handle, format!("tile:{}", metric.label()), cx);
        div()
            .id(("metric", ix))
            .debug_selector(move || format!("metric-{ix}"))
            .track_focus(&handle)
            .role(Role::ListItem)
            .aria_label(describe(metric, self.range, &points))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(Metric::ALL.len())
            .w(px(260.0))
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .bg(c.bg_raised)
            .border_1()
            .border_color(c.border_subtle)
            .shadow(theme.shadow(Elevation::Raised))
            .focus_glow_on(theme, c.bg_raised)
            .child(
                div()
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .child(metric.label()),
            )
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(space::S2))
                    .child(
                        div()
                            .type_style(&typography::TITLE_2)
                            .child(metric.format(last)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S0_5))
                            .type_style(&typography::SMALL)
                            .text_color(change_colour)
                            .child(icon::icon(
                                if up { Icon::ArrowUp } else { Icon::ArrowDown },
                                change_colour,
                            ))
                            .child(format!("{:.0} %", change.abs())),
                    ),
            )
            .child(sparkline(points, c.accent_solid).h(px(40.0)).w_full())
            .child(
                div()
                    .type_style(&typography::CAPTION)
                    .text_color(c.text_muted)
                    .child(format!("Over {}", self.range.phrase())),
            )
    }
}

/// A line through `points` (scaled to fit) with a faint fill under it.
fn sparkline(points: Vec<f32>, colour: Hsla) -> gpui::Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window, _| {
            if points.len() < 2 {
                return;
            }
            let (lo, hi) = points
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
            let span = (hi - lo).max(f32::EPSILON);
            let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (w, h) = (
                f32::from(bounds.size.width),
                f32::from(bounds.size.height) - 2.0,
            );
            let at = |i: usize, v: f32| {
                let x = x0 + w * i as f32 / (points.len() - 1) as f32;
                let y = y0 + 1.0 + h * (1.0 - (v - lo) / span);
                point(px(x), px(y))
            };
            let mut area = PathBuilder::fill();
            area.move_to(point(px(x0), px(y0 + h + 1.0)));
            for (i, &v) in points.iter().enumerate() {
                area.line_to(at(i, v));
            }
            area.line_to(point(px(x0 + w), px(y0 + h + 1.0)));
            area.close();
            if let Ok(path) = area.build() {
                window.paint_path(path, colour.opacity(0.12));
            }
            let mut line = PathBuilder::stroke(px(1.5));
            line.move_to(at(0, points[0]));
            for (i, &v) in points.iter().enumerate().skip(1) {
                line.line_to(at(i, v));
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, colour);
            }
        },
    )
}

impl Render for Metrics {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tiles.sync(window);
        let theme = cx.theme().clone();
        let tiles: Vec<_> = (0..Metric::ALL.len())
            .map(|i| self.tile(i, &theme, cx).into_any_element())
            .collect();
        let grid = focus::roving(
            div()
                .id("metric-tiles")
                .role(Role::List)
                .aria_label("Metrics")
                .flex()
                .flex_wrap()
                .gap(px(space::S3))
                .children(tiles),
            Axis::Both,
            |v: &mut Self| &mut v.tiles,
            |_, _, _, _| {},
            cx,
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::header("metrics-heading", "Metrics", 2, &theme).child(
                    div()
                        .relative()
                        .child(
                            select_button(
                                "metrics-range",
                                "Range",
                                self.range.label(),
                                &self.range_button,
                                &theme,
                            )
                            .compact()
                            .aria_expanded(self.menu.is_open())
                            .on_click(cx.listener(|v, _, w, cx| v.open_range(w, cx))),
                        )
                        .child(self.range_at.track()),
                ),
            )
            .child(
                screen::frame("console.metrics", "metrics", cx)
                    .flex_1()
                    .min_h_0()
                    .denied("The System Console is for operators. Ask a server operator.")
                    .child(
                        div()
                            .id("metrics-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .p(px(space::S4))
                            .child(grid),
                    ),
            )
            .children(self.menu.render())
    }
}
