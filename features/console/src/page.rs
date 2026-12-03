//! The System Console page: header, navigation and the chosen screen.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::*, px,
};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::choice::tab_panel;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{ActiveTheme, Dismiss, FocusGlow, Theme, TypographyExt, typography};

use crate::SCREENS;
use crate::chaos::Chaos;
use crate::events::EventTail;
use crate::live::{self, Environment, Live};
use crate::metrics::Metrics;
use crate::nodes::Nodes;
use crate::supervision::Supervision;

/// What the page asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleEvent {
    /// **Close** or Esc: back to where the person was.
    Close,
}

/// The navigation: each screen's short name and icon, in [`SCREENS`] order.
const NAV: [(&str, Icon); 5] = [
    ("Supervision tree", Icon::Users),
    ("Nodes and placement", Icon::Monitor),
    ("Event tail", Icon::File),
    ("Metrics", Icon::ArrowUp),
    ("Chaos controls", Icon::TriangleAlert),
];

/// Width of the navigation column.
const NAV_WIDTH: f32 = 232.0;

pub struct SystemConsole {
    live: Entity<Live>,
    current: usize,
    nav: RovingList,
    close: FocusHandle,
    supervision: Entity<Supervision>,
    nodes: Entity<Nodes>,
    events: Entity<EventTail>,
    metrics: Entity<Metrics>,
    chaos: Entity<Chaos>,
    _ticker: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ConsoleEvent> for SystemConsole {}

impl Focusable for SystemConsole {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.nav.handle(self.nav.active())
    }
}

impl SystemConsole {
    /// The console, showing the supervision tree, its clock running.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (live, ticker) = live::start(cx);
        let supervision = cx.new(|cx| Supervision::new(&live, cx));
        let nodes = cx.new(Nodes::new);
        let events = cx.new(|cx| EventTail::new(&live, window, cx));
        let metrics = cx.new(|cx| Metrics::new(&live, cx));
        let chaos = cx.new(|cx| Chaos::new(&live, cx));
        let labels = NAV.iter().map(|(l, _)| SharedString::from(*l)).collect();
        let close = cx.focus_handle().tab_stop(true);
        let redraw = cx.observe(&live, |_, _, cx| cx.notify());
        Self {
            live,
            current: 0,
            nav: RovingList::new(labels, false, cx),
            close,
            supervision,
            nodes,
            events,
            metrics,
            chaos,
            _ticker: ticker,
            _subscriptions: vec![redraw],
        }
    }

    /// Shows the screen with this [`SCREENS`] id; `false` if there is none.
    pub fn select(&mut self, screen_id: &str, _: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ix) = SCREENS.iter().position(|s| s.id == screen_id) else {
            return false;
        };
        self.show(ix, cx);
        true
    }

    /// The [`SCREENS`] id shown.
    #[must_use]
    pub fn current(&self) -> &'static str {
        SCREENS[self.current].id
    }

    #[must_use]
    pub fn environment(&self, cx: &App) -> Environment {
        self.live.read(cx).environment
    }

    /// Connects to `env` (mock: changes what the page allows).
    pub fn set_environment(&mut self, env: Environment, cx: &mut Context<Self>) {
        live::set_environment(&self.live, env, cx);
    }

    /// Seconds the page's clock has run.
    #[must_use]
    pub fn now(&self, cx: &App) -> u64 {
        self.live.read(cx).now
    }

    #[must_use]
    pub fn supervision(&self) -> &Entity<Supervision> {
        &self.supervision
    }

    #[must_use]
    pub fn nodes(&self) -> &Entity<Nodes> {
        &self.nodes
    }

    #[must_use]
    pub fn events(&self) -> &Entity<EventTail> {
        &self.events
    }

    #[must_use]
    pub fn metrics(&self) -> &Entity<Metrics> {
        &self.metrics
    }

    #[must_use]
    pub fn chaos(&self) -> &Entity<Chaos> {
        &self.chaos
    }

    fn show(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.current = ix;
        self.nav.select(ix);
        cx.notify();
    }

    fn nav_item(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let c = theme.colors;
        let (label, glyph) = NAV[ix];
        let on = ix == self.current;
        div()
            .id(("console-nav", ix))
            .debug_selector(move || format!("console-nav-{ix}"))
            .track_focus(&self.nav.handle(ix))
            .role(Role::Tab)
            .aria_label(label)
            .aria_selected(on)
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(NAV.len())
            .flex()
            .items_center()
            .gap(px(space::S2))
            .h(px(32.0))
            .px(px(space::S2))
            .rounded(px(radius::MD))
            .type_style(if on {
                &typography::BODY_STRONG
            } else {
                &typography::BODY
            })
            .text_color(if on { c.text_primary } else { c.text_secondary })
            .when(on, |d| d.bg(c.bg_selected))
            .cursor_pointer()
            .hover(move |s| s.bg(if on { c.bg_selected } else { c.bg_hover }))
            .focus_glow_on(theme, if on { c.bg_selected } else { c.bg_hover })
            .on_click(cx.listener(move |v, _, _, cx| v.show(ix, cx)))
            .child(icon::icon(
                glyph,
                if on { c.accent_text } else { c.text_muted },
            ))
            .child(label)
            .into_any_element()
    }

    fn screen(&self) -> AnyElement {
        match self.current {
            0 => self.supervision.clone().into_any_element(),
            1 => self.nodes.clone().into_any_element(),
            2 => self.events.clone().into_any_element(),
            3 => self.metrics.clone().into_any_element(),
            _ => self.chaos.clone().into_any_element(),
        }
    }
}

/// The environment as a coloured badge: production in the danger colour,
/// staging in the warning colour.
pub(crate) fn environment_badge(env: Environment, theme: &Theme) -> impl IntoElement + use<> {
    let c = theme.colors;
    let (dot, text) = match env {
        Environment::Production => (c.danger, c.danger_text),
        Environment::Staging => (c.warning, c.warning_text),
        Environment::Development => (c.success, c.success_text),
    };
    div()
        .id("console-environment")
        .debug_selector(move || format!("console-environment-{}", env.id()))
        .role(Role::Status)
        .aria_label(format!("Connected to {}", env.label()))
        .flex()
        .items_center()
        .gap(px(space::S1_5))
        .h(px(24.0))
        .px(px(space::S2))
        .rounded_full()
        .border_1()
        .border_color(dot)
        .type_style(&typography::CAPTION)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(text)
        .child(div().size(px(8.0)).rounded_full().bg(dot))
        .child(env.label())
}

impl Render for SystemConsole {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.nav.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        focus::name(&self.close, "button:Close System Console", cx);
        let env = self.live.read(cx).environment;
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(space::S3))
            .h(px(layout::HEADER))
            .px(px(space::S4))
            .border_b_1()
            .border_color(c.border_subtle)
            .child(
                div()
                    .id("console-heading")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label("System Console")
                    .type_style(&typography::TITLE_3)
                    .child("System Console"),
            )
            .child(environment_badge(env, &theme))
            .child(div().flex_1())
            .child(
                div()
                    .type_style(&typography::SMALL)
                    .text_color(c.text_muted)
                    .child("Operators only. Every action here is audited."),
            )
            .child(
                icon_button(
                    "console-close",
                    Icon::X,
                    "Close System Console",
                    &self.close,
                    &theme,
                )
                .aria_keyshortcuts("Escape")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(ConsoleEvent::Close))),
            );
        let items: Vec<_> = (0..NAV.len())
            .map(|ix| self.nav_item(ix, &theme, cx))
            .collect();
        let nav = focus::roving(
            div()
                .id("console-nav")
                .role(Role::TabList)
                .aria_label("System Console")
                .aria_orientation(gpui::Orientation::Vertical)
                .flex()
                .flex_col()
                .gap(px(space::S0_5))
                .children(items),
            Axis::Vertical,
            |v: &mut Self| &mut v.nav,
            |v, ix, _, cx| v.show(ix, cx),
            cx,
        );
        let name = NAV[self.current].0;
        div()
            .id("system-console")
            .debug_selector(|| "system-console".into())
            .key_context("SystemConsole")
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(ConsoleEvent::Close)))
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .flex_none()
                            .w(px(NAV_WIDTH))
                            .h_full()
                            .p(px(space::S2))
                            .bg(c.bg_sidebar)
                            .border_r_1()
                            .border_color(c.border_subtle)
                            .child(nav),
                    )
                    .child(
                        tab_panel("console-screen", name)
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.screen()),
                    ),
            )
    }
}
