//! Event tail (§6.3 "System Console"): the server's events as they happen
//! (time, level, source, message), newest at the bottom. Only the rows on
//! screen are drawn (`uniform_list`), however long the tail grows.
//!
//! **Filters.** A toggle per level (debug starts off), and a text filter
//! over source and message. **Pause** holds the tail still while events
//! keep arriving ("Resume (12 new)"); **Follow** keeps the newest in view.
//!
//! **Keys.** The level toggles (Enter or Space), the filter field (↓ goes
//! to the events), **Pause**, **Follow**, then the events: one tab stop; ↑ ↓,
//! Page Up / Page Down, Home / End. Moving up stops following; End follows
//! again.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Toggled, UniformListScrollHandle, Window,
    div, prelude::*, px, uniform_list,
};
use kizuna_client_core::mock as core;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::focus::{self, ROVING};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::text_editor::MoveDown;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp,
    SelectPrev, TextEditor, TextEditorEvent, Theme, TypographyExt, typography,
};

use crate::live::Live;
use crate::mock::{BACKLOG, EVENTS_PER_TICK, START, TEMPLATES, wobble};

/// Height of a row.
const ROW: f32 = 28.0;
/// Rows a Page Up / Page Down moves.
const PAGE_ROWS: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub const ALL: [Self; 4] = [Self::Debug, Self::Info, Self::Warn, Self::Error];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }

    fn of(n: u8) -> Self {
        Self::ALL[usize::from(n.min(3))]
    }
}

/// One line of the tail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerEvent {
    pub seq: u64,
    /// Seconds since midnight.
    pub at: u64,
    pub level: Level,
    pub source: &'static str,
    pub message: String,
}

impl ServerEvent {
    /// Event number `seq` (the mock server says the same thing every run).
    #[must_use]
    pub fn nth(seq: u64) -> Self {
        let template = usize::try_from(wobble(seq, 3, TEMPLATES.len() as u64)).unwrap_or(0);
        let (level, source, text) = TEMPLATES[template];
        let people = &core::PEOPLE;
        let person = people[usize::try_from(wobble(seq, 5, people.len() as u64)).unwrap_or(0)];
        let message = text
            .replace("{person}", person.name)
            .replace("{n}", &(wobble(seq, 9, 40) + 2).to_string());
        Self {
            seq,
            at: START + seq / EVENTS_PER_TICK,
            level: Level::of(level),
            source,
            message,
        }
    }

    /// "10:55:03".
    #[must_use]
    pub fn time(&self) -> String {
        let (h, m, s) = (self.at / 3600 % 24, self.at / 60 % 60, self.at % 60);
        format!("{h:02}:{m:02}:{s:02}")
    }
}

pub struct EventTail {
    events: Vec<ServerEvent>,
    /// Events that arrived while paused.
    pending: Vec<ServerEvent>,
    /// Indices into `events` that pass the filters.
    shown: Vec<usize>,
    levels: [bool; 4],
    filter: Entity<TextEditor>,
    paused: bool,
    follow: bool,
    /// The highlighted row (an index into `shown`).
    active: usize,
    seen: u64,
    list: FocusHandle,
    level_buttons: [FocusHandle; 4],
    pause: FocusHandle,
    follow_switch: FocusHandle,
    scroll: UniformListScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for EventTail {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl EventTail {
    pub fn new(live: &Entity<Live>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| {
            TextEditor::single_line("Filter events", cx)
                .placeholder("Filter by source or message")
                .pass_arrows()
        });
        let changed = cx.subscribe_in(&filter, window, |v, _, e: &TextEditorEvent, _, cx| {
            if *e == TextEditorEvent::Changed {
                v.refilter(cx);
            }
        });
        let observed = cx.observe(live, |v, live, cx| {
            let now = live.read(cx).now;
            v.advance(now, cx);
        });
        let list = cx.focus_handle().tab_stop(true);
        focus::name(&list, "list:Events", cx);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut view = Self {
            events: (0..BACKLOG).map(ServerEvent::nth).collect(),
            pending: Vec::new(),
            shown: Vec::new(),
            levels: [false, true, true, true],
            filter,
            paused: false,
            follow: true,
            active: 0,
            seen: 0,
            list,
            level_buttons: [stop(cx), stop(cx), stop(cx), stop(cx)],
            pause: stop(cx),
            follow_switch: stop(cx),
            scroll: UniformListScrollHandle::new(),
            _subscriptions: vec![changed, observed],
        };
        view.refilter(cx);
        view
    }

    /// Every event received (shown or not; not those held by Pause).
    #[must_use]
    pub fn total(&self) -> usize {
        self.events.len()
    }

    /// The events that pass the filters, oldest first.
    pub fn shown(&self) -> impl Iterator<Item = &ServerEvent> {
        self.shown.iter().map(|&i| &self.events[i])
    }

    #[must_use]
    pub fn shown_len(&self) -> usize {
        self.shown.len()
    }

    /// Events held while paused.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    #[must_use]
    pub fn follows(&self) -> bool {
        self.follow
    }

    #[must_use]
    pub fn level_on(&self, level: Level) -> bool {
        self.levels[level as usize]
    }

    /// The highlighted event.
    #[must_use]
    pub fn active(&self) -> Option<&ServerEvent> {
        self.shown.get(self.active).map(|&i| &self.events[i])
    }

    fn passes(&self, e: &ServerEvent, query: &str) -> bool {
        self.levels[e.level as usize]
            && (query.is_empty()
                || e.source.contains(query)
                || e.message.to_lowercase().contains(query))
    }

    fn query(&self, cx: &App) -> String {
        self.filter
            .read(cx)
            .editor()
            .plain_text()
            .trim()
            .to_lowercase()
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let keep = self.active().map(|e| e.seq);
        let query = self.query(cx);
        self.shown = (0..self.events.len())
            .filter(|&i| self.passes(&self.events[i], &query))
            .collect();
        self.active = keep
            .and_then(|seq| self.shown.iter().position(|&i| self.events[i].seq == seq))
            .unwrap_or(self.shown.len().saturating_sub(1));
        if self.follow {
            self.show_newest();
        }
        cx.notify();
    }

    fn show_newest(&mut self) {
        self.active = self.shown.len().saturating_sub(1);
        if !self.shown.is_empty() {
            self.scroll
                .scroll_to_item(self.active, ScrollStrategy::Bottom);
        }
    }

    fn advance(&mut self, now: u64, cx: &mut Context<Self>) {
        if now <= self.seen {
            return;
        }
        let first = BACKLOG + self.seen * EVENTS_PER_TICK;
        let last = BACKLOG + now * EVENTS_PER_TICK;
        self.seen = now;
        let new = (first..last).map(ServerEvent::nth);
        if self.paused {
            self.pending.extend(new);
        } else {
            self.append(new.collect(), cx);
        }
        cx.notify();
    }

    fn append(&mut self, new: Vec<ServerEvent>, cx: &mut Context<Self>) {
        let query = self.query(cx);
        for e in new {
            let pass = self.passes(&e, &query);
            self.events.push(e);
            if pass {
                self.shown.push(self.events.len() - 1);
            }
        }
        if self.follow {
            self.show_newest();
        }
    }

    pub fn toggle_level(&mut self, level: Level, cx: &mut Context<Self>) {
        let on = &mut self.levels[level as usize];
        *on = !*on;
        self.refilter(cx);
    }

    pub fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        self.paused = !self.paused;
        if !self.paused {
            let held = std::mem::take(&mut self.pending);
            self.append(held, cx);
        }
        cx.notify();
    }

    pub fn set_follow(&mut self, on: bool, cx: &mut Context<Self>) {
        self.follow = on;
        if on {
            self.show_newest();
        }
        cx.notify();
    }

    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        if self.shown.is_empty() {
            return;
        }
        let last = self.shown.len() - 1;
        self.active = to.min(last);
        // Reading back stops following; the newest follows again.
        self.follow = self.active == last;
        self.scroll
            .scroll_to_item(self.active, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.go(self.active.saturating_add_signed(by), cx);
    }

    fn label(e: &ServerEvent) -> String {
        format!(
            "{}, {}, {}: {}",
            e.time(),
            e.level.label(),
            e.source,
            e.message
        )
    }

    fn row(&self, ix: usize, theme: &Theme) -> gpui::AnyElement {
        let c = theme.colors;
        let e = &self.events[self.shown[ix]];
        let active = ix == self.active;
        let (glyph, colour) = match e.level {
            Level::Debug => (None, c.text_muted),
            Level::Info => (None, c.accent_text),
            Level::Warn => (Some(Icon::TriangleAlert), c.warning_text),
            Level::Error => (Some(Icon::CircleAlert), c.danger_text),
        };
        let seq = e.seq;
        div()
            .id(("event", ix))
            .debug_selector(move || format!("event-{seq}"))
            .role(Role::ListItem)
            .aria_label(Self::label(e))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.shown.len())
            .aria_selected(active)
            .when(active, |d| d.aria_active_descendant().bg(c.bg_selected))
            .h(px(ROW))
            .w_full()
            .flex()
            .items_center()
            .gap(px(space::S3))
            .px(px(space::S2))
            .rounded(px(radius::SM))
            .type_style(&typography::CODE)
            .child(
                div()
                    .flex_none()
                    .w(px(64.0))
                    .text_color(c.text_muted)
                    .child(e.time()),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(64.0))
                    .flex()
                    .items_center()
                    .gap(px(space::S1))
                    .text_color(colour)
                    .font_weight(FontWeight::SEMIBOLD)
                    .children(glyph.map(|g| icon::icon(g, colour).size(px(12.0))))
                    .child(e.level.label()),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(128.0))
                    .truncate()
                    .text_color(c.text_secondary)
                    .child(e.source),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(c.text_primary)
                    .child(e.message.clone()),
            )
            .into_any_element()
    }
}

impl Render for EventTail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let toggles: Vec<_> = Level::ALL
            .iter()
            .map(|&level| {
                let on = self.levels[level as usize];
                let handle = self.level_buttons[level as usize].clone();
                let label = level.label();
                focus::name(&handle, format!("toggle:{label}"), cx);
                div()
                    .id(("level", level as usize))
                    .debug_selector(move || format!("level-{label}"))
                    .track_focus(&handle)
                    .role(Role::Button)
                    .aria_label(format!("Show {label}"))
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .h(px(28.0))
                    .px(px(space::S3))
                    .flex()
                    .items_center()
                    .gap(px(space::S1))
                    .rounded_full()
                    .border_1()
                    .cursor_pointer()
                    .type_style(&typography::SMALL)
                    .map(|d| {
                        if on {
                            d.bg(c.accent_subtle)
                                .border_color(c.accent_solid)
                                .text_color(c.accent_text)
                        } else {
                            d.border_color(c.border_subtle).text_color(c.text_secondary)
                        }
                    })
                    .hover(|s| s.bg(c.bg_hover))
                    .focus_glow(&theme)
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle_level(level, cx)))
                    .when(on, |d| {
                        d.child(icon::icon(Icon::Check, c.accent_text).size(px(12.0)))
                    })
                    .child(label)
            })
            .collect();
        let pause_label: SharedString = if self.paused {
            if self.pending.is_empty() {
                "Resume".into()
            } else {
                format!("Resume ({} new)", self.pending.len()).into()
            }
        } else {
            "Pause".into()
        };
        let count = format!(
            "Showing {} of {} events",
            crate::thousands(self.shown.len() as u64),
            crate::thousands(self.events.len() as u64)
        );
        let n = self.shown.len();
        let list = uniform_list(
            "event-rows",
            n,
            cx.processor(move |v: &mut Self, range: std::ops::Range<usize>, _, cx| {
                let theme = cx.theme().clone();
                range.map(|ix| v.row(ix, &theme)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let toolbar = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(space::S2))
            .px(px(space::S4))
            .py(px(space::S3))
            .border_b_1()
            .border_color(c.border_subtle)
            .child(
                div()
                    .id("event-levels")
                    .role(Role::Group)
                    .aria_label("Levels")
                    .flex()
                    .gap(px(space::S1_5))
                    .children(toggles),
            )
            .child(
                div()
                    .w(px(260.0))
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .on_action(cx.listener(|v, _: &MoveDown, w, cx| {
                        if !v.shown.is_empty() {
                            w.focus(&v.list, cx);
                        }
                    }))
                    .child(icon::icon(Icon::Search, c.text_muted))
                    .child(div().flex_1().child(self.filter.clone())),
            )
            .child(div().flex_1())
            .child(
                button(
                    "events-pause",
                    pause_label,
                    ButtonStyle::Secondary,
                    &self.pause,
                    &theme,
                )
                .compact()
                .on_click(cx.listener(|v, _, _, cx| v.toggle_pause(cx))),
            )
            .child(
                switch("events-follow", "Follow", self.follow, &self.follow_switch)
                    .on_click(cx.listener(|v, _, _, cx| v.set_follow(!v.follow, cx))),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::header("events-heading", "Event tail", 2, &theme).child(
                    div()
                        .id("events-count")
                        .role(Role::Status)
                        .aria_label(count.clone())
                        .type_style(&typography::SMALL)
                        .text_color(c.text_muted)
                        .child(count),
                ),
            )
            .child(toolbar)
            .child(
                screen::frame("console.events", "events", cx)
                    .flex_1()
                    .min_h_0()
                    .empty(
                        Icon::Search,
                        "No events match",
                        "Turn on more levels, or change the filter.",
                    )
                    .denied("The System Console is for operators. Ask a server operator.")
                    .when(n == 0, |f| f.state(screen::ScreenState::Empty))
                    .child(
                        div()
                            .id("event-list")
                            .debug_selector(|| "event-list".into())
                            .track_focus(&self.list)
                            .key_context(ROVING)
                            .role(Role::List)
                            .aria_label("Events")
                            .size_full()
                            .p(px(space::S2))
                            .focus_glow_on(&theme, c.bg_app)
                            .on_action(cx.listener(|v, _: &SelectNext, _, cx| v.step(1, cx)))
                            .on_action(cx.listener(|v, _: &SelectPrev, _, cx| v.step(-1, cx)))
                            .on_action(cx.listener(|v, _: &SelectPageDown, _, cx| {
                                v.step(PAGE_ROWS as isize, cx);
                            }))
                            .on_action(cx.listener(|v, _: &SelectPageUp, _, cx| {
                                v.step(-(PAGE_ROWS as isize), cx);
                            }))
                            .on_action(cx.listener(|v, _: &SelectFirst, _, cx| v.go(0, cx)))
                            .on_action(cx.listener(|v, _: &SelectLast, _, cx| {
                                v.go(usize::MAX, cx);
                            }))
                            .child(list),
                    ),
            )
    }
}
