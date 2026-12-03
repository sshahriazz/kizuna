//! The Agents page: header, navigation and the chosen screen.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::choice::tab_panel;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{ActiveTheme, Dismiss, FocusGlow, Theme, TypographyExt, typography};

use crate::SCREENS;
use crate::activity::ActivityFeed;
use crate::approvals::Approvals;
use crate::connect::{ConnectAgent, ConnectEvent};
use crate::consent::{Consent, ConsentEvent};
use crate::kill_switch::KillSwitch;
use crate::model::Agents;

/// What the page asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentsEvent {
    /// **Close** or Esc: back to where the person was.
    Close,
}

/// The navigation: (label, icon, the [`SCREENS`] index it shows).
const NAV: [(&str, Icon, usize); 4] = [
    ("Connect agent", Icon::Plus, 0),
    ("Activity", Icon::Clock, 2),
    ("Pending approvals", Icon::Inbox, 3),
    ("Kill switch", Icon::CircleAlert, 4),
];

/// The navigation item that shows [`SCREENS`] index `screen` (consent
/// belongs to Connect agent).
fn nav_of(screen: usize) -> usize {
    NAV.iter().rposition(|(_, _, s)| *s <= screen).unwrap_or(0)
}

const NAV_WIDTH: f32 = 232.0;

pub struct AgentsPage {
    model: Entity<Agents>,
    current: usize,
    nav: RovingList,
    close: FocusHandle,
    connect: Entity<ConnectAgent>,
    consent: Entity<Consent>,
    activity: Entity<ActivityFeed>,
    approvals: Entity<Approvals>,
    kill_switch: Entity<KillSwitch>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AgentsEvent> for AgentsPage {}

impl Focusable for AgentsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.nav.handle(self.nav.active())
    }
}

impl AgentsPage {
    /// The page, showing Connect agent.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.new(|_| Agents::new());
        let connect = cx.new(|cx| ConnectAgent::new(&model, window, cx));
        let consent = cx.new(|cx| Consent::new(&model, cx));
        let activity = cx.new(|cx| ActivityFeed::new(&model, cx));
        let approvals = cx.new(|cx| Approvals::new(&model, cx));
        let kill_switch = cx.new(|cx| KillSwitch::new(&model, cx));
        let labels = NAV.iter().map(|(l, _, _)| SharedString::from(*l)).collect();
        let subs = vec![
            cx.observe(&model, |_, _, cx| cx.notify()),
            cx.subscribe_in(&connect, window, |v, _, e: &ConnectEvent, window, cx| {
                let ConnectEvent::Continue(agent) = e;
                let agent = agent.clone();
                v.consent.update(cx, |c, cx| c.set_agent(agent, cx));
                v.show(1, cx);
                let h = v.consent.read(cx).focus_handle(cx);
                window.focus(&h, cx);
            }),
            cx.subscribe_in(&consent, window, |v, _, e: &ConsentEvent, window, cx| {
                if let ConsentEvent::Granted(_) = e {
                    v.activity.update(cx, |a, cx| a.show_newest(cx));
                }
                let (screen, target) = match e {
                    ConsentEvent::Granted(_) => (2, v.activity.read(cx).focus_handle(cx)),
                    ConsentEvent::Cancelled => (0, v.connect.read(cx).focus_handle(cx)),
                };
                v.show(screen, cx);
                window.focus(&target, cx);
            }),
        ];
        Self {
            model,
            current: 0,
            nav: RovingList::new(labels, false, cx),
            close: cx.focus_handle().tab_stop(true),
            connect,
            consent,
            activity,
            approvals,
            kill_switch,
            _subscriptions: subs,
        }
    }

    /// Shows the screen with this [`SCREENS`] id; `false` if there is none.
    /// `"agents.consent"` asks for the agent chosen last (a sample one at
    /// first).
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

    /// The agents data every screen shows.
    #[must_use]
    pub fn model(&self) -> &Entity<Agents> {
        &self.model
    }

    #[must_use]
    pub fn connect(&self) -> &Entity<ConnectAgent> {
        &self.connect
    }

    #[must_use]
    pub fn consent(&self) -> &Entity<Consent> {
        &self.consent
    }

    #[must_use]
    pub fn activity(&self) -> &Entity<ActivityFeed> {
        &self.activity
    }

    #[must_use]
    pub fn approvals(&self) -> &Entity<Approvals> {
        &self.approvals
    }

    #[must_use]
    pub fn kill_switch(&self) -> &Entity<KillSwitch> {
        &self.kill_switch
    }

    fn show(&mut self, screen: usize, cx: &mut Context<Self>) {
        self.current = screen;
        self.nav.select(nav_of(screen));
        cx.notify();
    }

    fn nav_item(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let c = theme.colors;
        let (label, glyph, screen) = NAV[ix];
        let on = nav_of(self.current) == ix;
        let count = if screen == 3 {
            self.model.read(cx).approvals().len()
        } else {
            0
        };
        let stopped = screen == 4 && self.model.read(cx).stopped();
        div()
            .id(("agents-nav", ix))
            .debug_selector(move || format!("agents-nav-{ix}"))
            .track_focus(&self.nav.handle(ix))
            .role(Role::Tab)
            .aria_label(match (count, stopped) {
                (0, false) => label.to_owned(),
                (0, true) => format!("{label}, all agents stopped"),
                (n, _) => format!("{label}, {n} waiting"),
            })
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
            .on_click(cx.listener(move |v, _, _, cx| v.show(screen, cx)))
            .child(icon::icon(
                glyph,
                if on { c.accent_text } else { c.text_muted },
            ))
            .child(div().flex_1().child(label))
            .when(count > 0, |d| {
                d.child(
                    div()
                        .debug_selector(|| "approvals-badge".into())
                        .min_w(px(20.0))
                        .h(px(18.0))
                        .px(px(space::S1_5))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(c.accent_solid)
                        .type_style(&typography::CAPTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.text_on_accent)
                        .child(count.to_string()),
                )
            })
            .when(stopped, |d| {
                d.child(div().size(px(8.0)).rounded_full().bg(c.danger))
            })
            .into_any_element()
    }

    fn screen(&self) -> AnyElement {
        match self.current {
            0 => self.connect.clone().into_any_element(),
            1 => self.consent.clone().into_any_element(),
            2 => self.activity.clone().into_any_element(),
            3 => self.approvals.clone().into_any_element(),
            _ => self.kill_switch.clone().into_any_element(),
        }
    }
}

impl Render for AgentsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.nav.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        focus::name(&self.close, "button:Close agents", cx);
        let stopped = self.model.read(cx).stopped();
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
                    .id("agents-heading")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label("Agents")
                    .type_style(&typography::TITLE_3)
                    .child("Agents"),
            )
            .when(stopped, |d| {
                d.child(
                    div()
                        .id("agents-stopped-badge")
                        .role(Role::Status)
                        .aria_label("All agents are stopped")
                        .px(px(space::S2))
                        .rounded_full()
                        .border_1()
                        .border_color(c.danger)
                        .type_style(&typography::CAPTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.danger_text)
                        .child("All stopped"),
                )
            })
            .child(div().flex_1())
            .child(
                icon_button("agents-close", Icon::X, "Close agents", &self.close, &theme)
                    .aria_keyshortcuts("Escape")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(AgentsEvent::Close))),
            );
        let items: Vec<_> = (0..NAV.len())
            .map(|ix| self.nav_item(ix, &theme, cx))
            .collect();
        let nav = focus::roving(
            div()
                .id("agents-nav")
                .role(Role::TabList)
                .aria_label("Agents")
                .aria_orientation(gpui::Orientation::Vertical)
                .flex()
                .flex_col()
                .gap(px(space::S0_5))
                .children(items),
            Axis::Vertical,
            |v: &mut Self| &mut v.nav,
            |v, ix, _, cx| v.show(NAV[ix].2, cx),
            cx,
        );
        let name = SCREENS[self.current].name;
        div()
            .id("agents-page")
            .debug_selector(|| "agents-page".into())
            .key_context("AgentsPage")
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(AgentsEvent::Close)))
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
                        tab_panel("agents-screen", name)
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.screen()),
                    ),
            )
    }
}
