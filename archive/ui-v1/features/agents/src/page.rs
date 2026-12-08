//! The Agents page: header, navigation and the chosen screen.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Subscription, Window, div, prelude::*,
};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::choice::tab_panel;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::layout;
use kizuna_ui_kit::list_item::{nav_item, side_nav};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::{ActiveTheme, Dismiss, Theme, badge, badge::Tone};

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
        nav_item(
            ("agents-nav", ix),
            match (count, stopped) {
                (0, false) => label.to_owned(),
                (0, true) => format!("{label}, all agents stopped"),
                (n, _) => format!("{label}, {n} waiting"),
            },
            on,
        )
        .debug_selector(move || format!("agents-nav-{ix}"))
        .focusable(&self.nav.handle(ix))
        .aria_position_in_set(ix + 1)
        .aria_size_of_set(NAV.len())
        .on_click(cx.listener(move |v, _, _, cx| v.show(screen, cx)))
        .child(icon::icon(
            glyph,
            if on { c.accent_text } else { c.text_muted },
        ))
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when(count > 0, |d| {
            d.child(
                badge::count(count, Tone::Accent, theme)
                    .debug_selector(|| "approvals-badge".into()),
            )
        })
        .when(stopped, |d| d.child(badge::dot(c.danger, 8.0)))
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
        let header = screen::header("agents-heading", "Agents", 1, &theme)
            .when(stopped, |d| {
                d.child(
                    badge::pill("All stopped", Tone::Danger, &theme)
                        .id("agents-stopped-badge")
                        .role(Role::Status)
                        .aria_label("All agents are stopped"),
                )
            })
            .child(
                icon_button("agents-close", Icon::X, "Close agents", &self.close, &theme)
                    .aria_keyshortcuts("Escape")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(AgentsEvent::Close))),
            );
        let items: Vec<_> = (0..NAV.len())
            .map(|ix| self.nav_item(ix, &theme, cx))
            .collect();
        let nav = focus::roving(
            side_nav("agents-nav", "Agents", &theme).children(items),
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
                layout::split(
                    nav,
                    tab_panel("agents-screen", name)
                        .flex_1()
                        .min_h_0()
                        .child(self.screen()),
                )
                .flex_1(),
            )
    }
}
