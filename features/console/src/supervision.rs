//! Supervision tree (§6.3 "System Console"): every supervisor and process
//! of the server, live: its status, how often it has restarted and how full
//! its mailbox is (a bar and a number; amber past 70 %, red past 90 %).
//!
//! **Live.** The numbers move every second; **Pause** holds them still
//! ("Updated 12s ago" counts on) and **Resume** catches up. Now and then a
//! process crashes and its supervisor restarts it (its counter goes up).
//!
//! **Keys.** **Pause**, then the tree: one tab stop; ↑ ↓ move, Home / End,
//! → expands a supervisor (or goes to its first child), ← collapses it (or
//! goes to the parent), Enter toggles, typing jumps to a name. Then
//! **Restart** for the selected process.

use std::time::Instant;

use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px, relative,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, ROVING, TypeAhead};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, SelectFirst, SelectLast, SelectNext, SelectPrev, Theme, TypographyExt,
    typography,
};

use crate::live::Live;
use crate::mock::{self, wobble};

/// A process crashes (and is restarted) every this many seconds.
pub const CRASH_EVERY: u64 = 10;
/// Height of a row.
const ROW: f32 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcStatus {
    Running,
    /// Its supervisor is starting it again.
    Restarting,
}

impl ProcStatus {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Restarting => "Restarting",
        }
    }
}

/// A supervisor or process in the tree.
#[derive(Debug, Clone)]
pub struct Proc {
    pub name: SharedString,
    pub kind: &'static str,
    pub depth: usize,
    pub parent: Option<usize>,
    pub supervisor: bool,
    pub expanded: bool,
    pub status: ProcStatus,
    pub restarts: u32,
    pub mailbox: u32,
    pub capacity: u32,
    load: u32,
    /// Running again at this second.
    back_at: u64,
}

pub struct Supervision {
    procs: Vec<Proc>,
    /// The selected process (an index into `procs`).
    active: usize,
    paused: bool,
    /// The clock's last second seen, and when the numbers last moved.
    seen: u64,
    updated: u64,
    tree: FocusHandle,
    pause: FocusHandle,
    restart: FocusHandle,
    scroll: ScrollHandle,
    type_ahead: TypeAhead,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Supervision {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.tree.clone()
    }
}

impl Supervision {
    pub fn new(live: &Entity<Live>, cx: &mut Context<Self>) -> Self {
        let mut parents: Vec<usize> = Vec::new();
        let procs = mock::tree()
            .into_iter()
            .enumerate()
            .map(|(i, seed)| {
                parents.truncate(seed.depth);
                let parent = parents.last().copied();
                parents.push(i);
                Proc {
                    name: seed.name.into(),
                    kind: seed.kind,
                    depth: seed.depth,
                    parent,
                    supervisor: seed.supervisor,
                    expanded: seed.expanded,
                    status: ProcStatus::Running,
                    restarts: seed.restarts,
                    mailbox: seed.load,
                    capacity: seed.capacity,
                    load: seed.load,
                    back_at: 0,
                }
            })
            .collect();
        let tree = cx.focus_handle().tab_stop(true);
        focus::name(&tree, "tree:Supervision tree", cx);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let observed = cx.observe(live, |v, live, cx| {
            let now = live.read(cx).now;
            v.advance(now, cx);
        });
        let mut view = Self {
            procs,
            active: 0,
            paused: false,
            seen: 0,
            updated: 0,
            tree,
            pause: stop(cx),
            restart: stop(cx),
            scroll: ScrollHandle::new(),
            type_ahead: TypeAhead::default(),
            _subscriptions: vec![observed],
        };
        view.update_numbers(0);
        view
    }

    #[must_use]
    pub fn procs(&self) -> &[Proc] {
        &self.procs
    }

    /// The process called `name`.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Proc> {
        self.procs.iter().find(|p| p.name == name)
    }

    /// The selected process's name.
    #[must_use]
    pub fn active(&self) -> &SharedString {
        &self.procs[self.active].name
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// "Updated 1s ago".
    #[must_use]
    pub fn updated_label(&self) -> String {
        format!(
            "Updated {}s ago",
            self.seen.saturating_sub(self.updated) + 1
        )
    }

    /// The names of the rows shown (inside expanded supervisors), in order.
    #[must_use]
    pub fn visible_names(&self) -> Vec<SharedString> {
        self.visible()
            .into_iter()
            .map(|i| self.procs[i].name.clone())
            .collect()
    }

    fn visible(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.procs.len());
        // The depth below which rows are hidden (inside a collapsed one).
        let mut hide_below: Option<usize> = None;
        for (i, p) in self.procs.iter().enumerate() {
            if let Some(d) = hide_below {
                if p.depth > d {
                    continue;
                }
                hide_below = None;
            }
            out.push(i);
            if p.supervisor && !p.expanded {
                hide_below = Some(p.depth);
            }
        }
        out
    }

    fn children(&self, ix: usize) -> impl Iterator<Item = usize> + '_ {
        self.procs
            .iter()
            .enumerate()
            .filter(move |(_, p)| p.parent == Some(ix))
            .map(|(i, _)| i)
    }

    /// Everything under `ix`.
    fn descendants(&self, ix: usize) -> Vec<usize> {
        let depth = self.procs[ix].depth;
        self.procs[ix + 1..]
            .iter()
            .take_while(|p| p.depth > depth)
            .enumerate()
            .map(|(k, _)| ix + 1 + k)
            .collect()
    }

    /// Catches up with the clock: one step a second unless paused.
    fn advance(&mut self, now: u64, cx: &mut Context<Self>) {
        if now <= self.seen {
            return;
        }
        while self.seen < now {
            self.seen += 1;
            if !self.paused {
                self.step(self.seen);
            }
        }
        cx.notify();
    }

    fn step(&mut self, tick: u64) {
        self.updated = tick;
        for p in &mut self.procs {
            if p.status == ProcStatus::Restarting && tick >= p.back_at {
                p.status = ProcStatus::Running;
            }
        }
        if tick.is_multiple_of(CRASH_EVERY) {
            let workers: Vec<usize> = (0..self.procs.len())
                .filter(|&i| !self.procs[i].supervisor)
                .collect();
            let n = workers.len() as u64;
            let victim = workers[usize::try_from(wobble(tick, 7, n)).unwrap_or(0)];
            self.crash(victim, tick);
        }
        self.update_numbers(tick);
    }

    fn update_numbers(&mut self, tick: u64) {
        for (i, p) in self.procs.iter_mut().enumerate() {
            if p.status == ProcStatus::Restarting {
                p.mailbox = 0;
                continue;
            }
            // ±40 % around its usual depth.
            let swing = wobble(tick, i as u64, 81) as f32 / 100.0 - 0.4;
            let depth = (p.load as f32 * (1.0 + swing)).round().max(0.0) as u32;
            p.mailbox = depth.min(p.capacity);
        }
    }

    fn crash(&mut self, ix: usize, now: u64) {
        let p = &mut self.procs[ix];
        p.restarts += 1;
        p.status = ProcStatus::Restarting;
        p.mailbox = 0;
        p.back_at = now + 1;
    }

    /// Restarts process `ix` (a supervisor restarts everything under it).
    pub fn restart(&mut self, ix: usize, cx: &mut Context<Self>) {
        let now = self.seen;
        for i in std::iter::once(ix).chain(self.descendants(ix)) {
            self.crash(i, now);
        }
        cx.notify();
    }

    /// Restarts the selected process.
    pub fn restart_active(&mut self, cx: &mut Context<Self>) {
        self.restart(self.active, cx);
    }

    pub fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        self.paused = !self.paused;
        if !self.paused {
            // Catch up at once.
            self.step(self.seen);
        }
        cx.notify();
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.active = ix;
        if let Some(row) = self.visible().iter().position(|&i| i == ix) {
            self.scroll.scroll_to_item(row);
        }
        cx.notify();
    }

    fn step_visible(&mut self, by: isize, cx: &mut Context<Self>) {
        self.type_ahead.reset();
        let visible = self.visible();
        let at = visible.iter().position(|&i| i == self.active).unwrap_or(0);
        let to = at
            .saturating_add_signed(by)
            .min(visible.len().saturating_sub(1));
        self.select(visible[to], cx);
    }

    fn edge(&mut self, last: bool, cx: &mut Context<Self>) {
        self.type_ahead.reset();
        let visible = self.visible();
        let to = if last { visible.len() - 1 } else { 0 };
        self.select(visible[to], cx);
    }

    /// → : expand, or go to the first child.
    fn right(&mut self, cx: &mut Context<Self>) {
        let ix = self.active;
        if !self.procs[ix].supervisor {
            return;
        }
        if self.procs[ix].expanded {
            let first = self.children(ix).next();
            if let Some(first) = first {
                self.select(first, cx);
            }
        } else {
            self.procs[ix].expanded = true;
            cx.notify();
        }
    }

    /// ← : collapse, or go to the parent.
    fn left(&mut self, cx: &mut Context<Self>) {
        let ix = self.active;
        if self.procs[ix].supervisor && self.procs[ix].expanded {
            self.procs[ix].expanded = false;
            cx.notify();
        } else if let Some(parent) = self.procs[ix].parent {
            self.select(parent, cx);
        }
    }

    /// Expands or collapses supervisor `ix`.
    pub fn toggle(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.procs[ix].supervisor {
            self.procs[ix].expanded = !self.procs[ix].expanded;
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.modifiers.modified() {
            return;
        }
        match k.key.as_str() {
            "left" => self.left(cx),
            "right" => self.right(cx),
            _ => {
                let Some(typed) = focus::typed_letter(event) else {
                    return;
                };
                let visible = self.visible();
                let labels: Vec<SharedString> = visible
                    .iter()
                    .map(|&i| self.procs[i].name.clone())
                    .collect();
                let at = visible.iter().position(|&i| i == self.active).unwrap_or(0);
                let found = self.type_ahead.find(typed, Instant::now(), &labels, at);
                match found {
                    Some(found) => self.select(visible[found], cx),
                    None => return,
                }
            }
        }
        cx.stop_propagation();
    }

    fn label(&self, ix: usize) -> String {
        let p = &self.procs[ix];
        format!(
            "{}, {}, {}, {} restart{}, mailbox {} of {}",
            p.name,
            p.kind,
            p.status.label().to_lowercase(),
            p.restarts,
            if p.restarts == 1 { "" } else { "s" },
            p.mailbox,
            p.capacity
        )
    }

    fn row(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme.colors;
        let p = &self.procs[ix];
        let active = ix == self.active;
        let siblings: Vec<usize> = match p.parent {
            Some(parent) => self.children(parent).collect(),
            None => vec![ix],
        };
        let position = siblings.iter().position(|&i| i == ix).unwrap_or(0);
        let fill = p.mailbox as f32 / p.capacity.max(1) as f32;
        let bar = if fill > 0.9 {
            c.danger
        } else if fill > 0.7 {
            c.warning
        } else {
            c.accent_solid
        };
        let name = p.name.clone();
        div()
            .id(("proc", ix))
            .debug_selector(move || format!("proc-{name}"))
            .role(Role::TreeItem)
            .aria_label(self.label(ix))
            .aria_level(p.depth + 1)
            .aria_selected(active)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(siblings.len())
            .when(p.supervisor, |d| d.aria_expanded(p.expanded))
            .when(active, |d| d.aria_active_descendant().bg(c.bg_selected))
            .flex()
            .items_center()
            .gap(px(space::S3))
            .h(px(ROW))
            .px(px(space::S2))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .hover(move |s| s.bg(if active { c.bg_selected } else { c.bg_hover }))
            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                if let ClickEvent::Mouse(_) = e {
                    v.select(ix, cx);
                    if e.click_count() > 1 {
                        v.toggle(ix, cx);
                    }
                    w.focus(&v.tree, cx);
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(space::S1_5))
                    .pl(px(space::S4 * p.depth as f32))
                    .child(div().flex_none().w(px(16.0)).when(p.supervisor, |d| {
                        d.child(icon::icon(
                            if p.expanded {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronRight
                            },
                            c.text_muted,
                        ))
                    }))
                    .when(p.kind == "ChannelActor", |d| {
                        d.child(icon::icon(Icon::Hash, c.text_muted))
                    })
                    .child(
                        div()
                            .truncate()
                            .type_style(if p.supervisor {
                                &typography::BODY_STRONG
                            } else {
                                &typography::BODY
                            })
                            .child(p.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(p.kind),
                    ),
            )
            .child(status_pill(p.status, theme))
            .child(
                div()
                    .flex_none()
                    .w(px(72.0))
                    .text_right()
                    .type_style(&typography::SMALL)
                    .text_color(if p.restarts > 0 {
                        c.text_primary
                    } else {
                        c.text_muted
                    })
                    .child(p.restarts.to_string()),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(140.0))
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(
                        div()
                            .flex_1()
                            .h(px(6.0))
                            .rounded_full()
                            .bg(c.bg_hover)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(fill.max(0.01))).bg(bar)),
                    )
                    .child(
                        div()
                            .w(px(40.0))
                            .text_right()
                            .type_style(&typography::SMALL)
                            .child(p.mailbox.to_string()),
                    ),
            )
    }

    fn details(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme.colors;
        let p = &self.procs[self.active];
        let line = |k: &'static str, v: String| {
            div()
                .flex()
                .gap(px(space::S2))
                .type_style(&typography::SMALL)
                .child(div().w(px(80.0)).text_color(c.text_muted).child(k))
                .child(div().flex_1().child(v))
        };
        let restart_label = format!("Restart {}", p.name);
        let under = self.descendants(self.active).len();
        div()
            .id("proc-details")
            .role(Role::Region)
            .aria_label(format!("{} details", p.name))
            .flex_none()
            .w(px(260.0))
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_subtle)
            .bg(c.bg_raised)
            .child(
                div()
                    .id("proc-details-heading")
                    .role(Role::Heading)
                    .aria_level(3)
                    .aria_label(p.name.clone())
                    .type_style(&typography::BODY_STRONG)
                    .child(p.name.clone()),
            )
            .child(line("Kind", p.kind.to_owned()))
            .child(line("Status", p.status.label().to_owned()))
            .child(line("Restarts", p.restarts.to_string()))
            .child(line(
                "Mailbox",
                format!(
                    "{} of {}",
                    p.mailbox,
                    crate::thousands(u64::from(p.capacity))
                ),
            ))
            .when(under > 0, |d| {
                d.child(
                    div()
                        .type_style(&typography::CAPTION)
                        .text_color(c.text_muted)
                        .child(format!(
                            "Restarting it restarts the {under} processes under it."
                        )),
                )
            })
            .child(
                button(
                    "proc-restart",
                    restart_label,
                    ButtonStyle::Secondary,
                    &self.restart,
                    theme,
                )
                .child(
                    div()
                        .ml(px(space::S1_5))
                        .child(icon::icon(Icon::RefreshCw, c.text_secondary)),
                )
                .on_click(cx.listener(|v, _, _, cx| v.restart_active(cx))),
            )
    }
}

pub(crate) fn status_pill(status: ProcStatus, theme: &Theme) -> impl IntoElement + use<> {
    let c = theme.colors;
    let (dot, text) = match status {
        ProcStatus::Running => (c.success, c.text_secondary),
        ProcStatus::Restarting => (c.warning, c.warning_text),
    };
    div()
        .flex_none()
        .w(px(96.0))
        .flex()
        .items_center()
        .gap(px(space::S1_5))
        .type_style(&typography::SMALL)
        .text_color(text)
        .child(div().size(px(8.0)).rounded_full().bg(dot))
        .child(status.label())
}

/// Column headings over a table-like list.
pub(crate) fn column(text: &'static str, width: Option<f32>, theme: &Theme) -> gpui::Div {
    let d = div()
        .type_style(&typography::CAPTION)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.colors.text_muted)
        .child(text);
    match width {
        Some(w) => d.flex_none().w(px(w)),
        None => d.flex_1(),
    }
}

impl Render for Supervision {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let pause_label = if self.paused { "Resume" } else { "Pause" };
        let updated = if self.paused {
            format!("Paused. {}", self.updated_label())
        } else {
            self.updated_label()
        };
        let rows: Vec<_> = self
            .visible()
            .into_iter()
            .map(|i| self.row(i, &theme, cx).into_any_element())
            .collect();
        let tree = div()
            .id("supervision-tree")
            .debug_selector(|| "supervision-tree".into())
            .track_focus(&self.tree)
            .key_context(ROVING)
            .role(Role::Tree)
            .aria_label("Supervision tree")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(space::S1))
            .rounded(px(radius::LG))
            .focus_glow_on(&theme, c.bg_app)
            .on_action(cx.listener(|v, _: &SelectNext, _, cx| v.step_visible(1, cx)))
            .on_action(cx.listener(|v, _: &SelectPrev, _, cx| v.step_visible(-1, cx)))
            .on_action(cx.listener(|v, _: &SelectFirst, _, cx| v.edge(false, cx)))
            .on_action(cx.listener(|v, _: &SelectLast, _, cx| v.edge(true, cx)))
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, _, cx| v.on_key(e, cx)))
            .on_click(cx.listener(|v, e: &ClickEvent, _, cx| {
                if let ClickEvent::Keyboard(_) = e {
                    v.toggle(v.active, cx);
                }
            }))
            .children(rows);
        let toolbar = screen::header("supervision-heading", "Supervision tree", 2, &theme)
            .child(
                div()
                    .id("supervision-updated")
                    .debug_selector(|| "supervision-updated".into())
                    .role(Role::Status)
                    .aria_label(updated.clone())
                    .flex()
                    .items_center()
                    .gap(px(space::S1_5))
                    .type_style(&typography::SMALL)
                    .text_color(c.text_muted)
                    .child(div().size(px(8.0)).rounded_full().bg(if self.paused {
                        c.text_muted
                    } else {
                        c.success
                    }))
                    .child(updated),
            )
            .child(
                button(
                    "supervision-pause",
                    pause_label,
                    ButtonStyle::Secondary,
                    &self.pause,
                    &theme,
                )
                .compact()
                .on_click(cx.listener(|v, _, _, cx| v.toggle_pause(cx))),
            );
        div().size_full().flex().flex_col().child(toolbar).child(
            screen::frame("console.supervision", "the supervision tree", cx)
                .flex_1()
                .min_h_0()
                .denied("The System Console is for operators. Ask a server operator.")
                .child(
                    div()
                        .size_full()
                        .flex()
                        .gap(px(space::S4))
                        .p(px(space::S4))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(space::S1))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(space::S3))
                                        .px(px(space::S3))
                                        .child(column("Process", None, &theme))
                                        .child(column("Status", Some(96.0), &theme))
                                        .child(column("Restarts", Some(72.0), &theme).text_right())
                                        .child(column("Mailbox", Some(140.0), &theme)),
                                )
                                .child(tree),
                        )
                        .child(self.details(&theme, cx)),
                ),
        )
    }
}
