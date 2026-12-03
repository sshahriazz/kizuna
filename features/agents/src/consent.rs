//! Grant consent screen (§6.3 "Agents"): who is asking for access, what it
//! may do (each scope a checkbox with a plain explanation), in which
//! channels, and for how long. **Grant access** connects the agent, records
//! it in the activity feed and queues its first post for approval;
//! **Cancel** goes back to the catalogue.
//!
//! At least one scope must be chosen, and scopes that work in channels
//! need at least one channel; what's missing is said when granting.
//!
//! **Keys.** The scope checkboxes (Space toggles), the channels (one tab
//! stop: arrows move, Space chooses), the expiry (one tab stop: arrows
//! choose), then **Cancel** and **Grant access**.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::{Check, checkbox, radio_group};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, Theme, TypographyExt, form, typography};

use crate::model::{AgentInfo, Agents, Expiry, Scope, catalogue};

/// What the consent screen tells the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentEvent {
    /// Access was granted to this agent.
    Granted(SharedString),
    /// Back to the catalogue, nothing granted.
    Cancelled,
}

pub struct Consent {
    model: Entity<Agents>,
    agent: AgentInfo,
    scopes: [bool; Scope::ALL.len()],
    scope_boxes: Vec<FocusHandle>,
    channels: Vec<&'static str>,
    chosen: Vec<bool>,
    channel_list: RovingList,
    expiry: Expiry,
    expiry_list: RovingList,
    problem: Option<&'static str>,
    cancel: FocusHandle,
    grant: FocusHandle,
}

impl EventEmitter<ConsentEvent> for Consent {}

impl Focusable for Consent {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.scope_boxes[0].clone()
    }
}

impl Consent {
    /// The consent screen for a sample agent (the first in the catalogue).
    pub fn new(model: &Entity<Agents>, cx: &mut Context<Self>) -> Self {
        let channels: Vec<&'static str> = mock::channels().map(|c| c.id).collect();
        let labels = channels.iter().map(|c| SharedString::from(*c)).collect();
        let expiry_labels = Expiry::ALL
            .iter()
            .map(|e| SharedString::from(e.label()))
            .collect();
        let mut view = Self {
            model: model.clone(),
            agent: catalogue(0),
            scopes: [false; Scope::ALL.len()],
            scope_boxes: Scope::ALL
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            chosen: vec![false; channels.len()],
            channels,
            channel_list: RovingList::new(labels, false, cx),
            expiry: Expiry::default(),
            expiry_list: RovingList::new(expiry_labels, true, cx),
            problem: None,
            cancel: cx.focus_handle().tab_stop(true),
            grant: cx.focus_handle().tab_stop(true),
        };
        view.set_agent(catalogue(0), cx);
        view
    }

    /// Asks for `agent`, with suggested scopes: read and post in its usual
    /// channel, for 30 days.
    pub fn set_agent(&mut self, agent: AgentInfo, cx: &mut Context<Self>) {
        self.scopes = [true, true, false, false, false];
        for (i, c) in self.channels.iter().enumerate() {
            self.chosen[i] = *c == agent.home;
        }
        self.expiry = Expiry::default();
        self.expiry_list.select(
            Expiry::ALL
                .iter()
                .position(|e| *e == self.expiry)
                .unwrap_or(0),
        );
        self.problem = None;
        self.agent = agent;
        cx.notify();
    }

    #[must_use]
    pub fn agent(&self) -> &AgentInfo {
        &self.agent
    }

    #[must_use]
    pub fn scopes(&self) -> Vec<Scope> {
        Scope::ALL
            .iter()
            .zip(self.scopes)
            .filter(|(_, on)| *on)
            .map(|(s, _)| *s)
            .collect()
    }

    #[must_use]
    pub fn channels(&self) -> Vec<&'static str> {
        self.channels
            .iter()
            .zip(&self.chosen)
            .filter(|(_, on)| **on)
            .map(|(c, _)| *c)
            .collect()
    }

    #[must_use]
    pub fn expiry(&self) -> Expiry {
        self.expiry
    }

    /// What stopped the last **Grant access**.
    #[must_use]
    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }

    pub fn toggle_scope(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(on) = self.scopes.get_mut(ix) {
            *on = !*on;
            self.problem = None;
            cx.notify();
        }
    }

    pub fn toggle_channel(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(on) = self.chosen.get_mut(ix) {
            *on = !*on;
            self.problem = None;
            cx.notify();
        }
    }

    pub fn set_expiry(&mut self, expiry: Expiry, cx: &mut Context<Self>) {
        self.expiry = expiry;
        cx.notify();
    }

    fn needs_channels(&self) -> bool {
        self.scopes().iter().any(|s| s.in_channels())
    }

    /// **Grant access**: connects the agent, or says what is missing.
    pub fn grant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scopes = self.scopes();
        let channels = if self.needs_channels() {
            self.channels()
        } else {
            Vec::new()
        };
        self.problem = if scopes.is_empty() {
            Some("Choose at least one thing it can do.")
        } else if self.needs_channels() && channels.is_empty() {
            Some("Choose at least one channel it can work in.")
        } else {
            None
        };
        if self.problem.is_some() {
            window.focus(&self.scope_boxes[0], cx);
            cx.notify();
            return;
        }
        let agent = self.agent.clone();
        let name = agent.name.clone();
        let expiry = self.expiry;
        self.model
            .update(cx, |m, cx| m.grant(agent, scopes, channels, expiry, cx));
        cx.emit(ConsentEvent::Granted(name));
    }

    fn section(id: &'static str, title: &'static str, theme: &Theme) -> impl IntoElement {
        div()
            .id(id)
            .role(Role::Heading)
            .aria_level(3)
            .aria_label(title)
            .pt(px(space::S2))
            .type_style(&typography::BODY_STRONG)
            .text_color(theme.colors.text_primary)
            .child(title)
    }
}

impl Render for Consent {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.channel_list.sync(window);
        self.expiry_list.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let workspace = mock::WORKSPACES[0].name;
        let a = &self.agent;
        let who = div()
            .id("consent-who")
            .role(Role::Region)
            .aria_label(format!("{} by {}", a.name, a.maker))
            .flex()
            .items_start()
            .gap(px(space::S3))
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .bg(c.bg_raised)
            .border_1()
            .border_color(c.border_subtle)
            .child(
                div()
                    .flex_none()
                    .size(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::MD))
                    .bg(c.accent_subtle)
                    .child(icon::icon(Icon::User, c.accent_text)),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(space::S1))
                    .child(
                        div()
                            .type_style(&typography::BODY_STRONG)
                            .child(format!("{} wants access to {workspace}", a.name)),
                    )
                    .child(
                        div()
                            .type_style(&typography::SMALL)
                            .text_color(c.text_muted)
                            .child(if a.custom {
                                "A custom agent. Only connect agents you trust.".to_owned()
                            } else {
                                format!("Made by {}", a.maker)
                            }),
                    )
                    .child(
                        div()
                            .type_style(&typography::SMALL)
                            .text_color(c.text_secondary)
                            .child(a.description.clone()),
                    ),
            );
        let scope_rows: Vec<_> = Scope::ALL
            .iter()
            .enumerate()
            .map(|(i, s)| {
                div()
                    .flex()
                    .flex_col()
                    .child(
                        checkbox(
                            ("scope", i),
                            s.label(),
                            if self.scopes[i] {
                                Check::On
                            } else {
                                Check::Off
                            },
                            &self.scope_boxes[i],
                        )
                        .on_click(cx.listener(move |v, _, _, cx| v.toggle_scope(i, cx))),
                    )
                    .child(div().pl(px(space::S8)).child(form::hint(
                        ("scope-hint", i),
                        s.explanation(),
                        &theme,
                    )))
            })
            .collect();
        let needs_channels = self.needs_channels();
        let channel_boxes: Vec<_> = self
            .channels
            .iter()
            .enumerate()
            .map(|(i, ch)| {
                checkbox(
                    ("channel", i),
                    format!("#{ch}"),
                    if self.chosen[i] {
                        Check::On
                    } else {
                        Check::Off
                    },
                    &self.channel_list.handle(i),
                )
                .disabled(!needs_channels)
                .on_click(cx.listener(move |v, _, _, cx| v.toggle_channel(i, cx)))
                .into_any_element()
            })
            .collect();
        let channels = focus::roving(
            div()
                .id("consent-channels")
                .role(Role::Group)
                .aria_label("Channels")
                .flex()
                .flex_wrap()
                .gap(px(space::S1))
                .children(channel_boxes),
            Axis::Both,
            |v: &mut Self| &mut v.channel_list,
            |_, _, _, _| {},
            cx,
        );
        let expiry_labels: Vec<SharedString> = Expiry::ALL
            .iter()
            .map(|e| SharedString::from(e.label()))
            .collect();
        let selected = Expiry::ALL
            .iter()
            .position(|e| *e == self.expiry)
            .unwrap_or(0);
        let this = cx.entity().downgrade();
        let expiry = focus::roving(
            radio_group(
                "consent-expiry",
                "Access lasts",
                &expiry_labels,
                selected,
                &self.expiry_list,
                move |ix, _, cx| {
                    this.update(cx, |v, cx| v.set_expiry(Expiry::ALL[ix], cx))
                        .ok();
                },
                &theme,
            ),
            Axis::Both,
            |v: &mut Self| &mut v.expiry_list,
            |v, ix, _, cx| v.set_expiry(Expiry::ALL[ix], cx),
            cx,
        );
        let name = a.name.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(screen::header("consent-heading", format!("Connect {name}"), 2, &theme))
            .child(
                screen::frame("agents.consent", "the request", cx)
                    .flex_1()
                    .min_h_0()
                    .denied("Granting access to agents needs the Manage agents permission. Ask a workspace admin.")
                    .child(
                        div()
                            .id("consent-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .max_w(px(640.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S3))
                                    .p(px(space::S4))
                                    .child(who)
                                    .child(Self::section("consent-scopes", "What it can do", &theme))
                                    .child(
                                        div()
                                            .id("consent-scope-list")
                                            .role(Role::Group)
                                            .aria_label("What it can do")
                                            .flex()
                                            .flex_col()
                                            .gap(px(space::S1))
                                            .children(scope_rows),
                                    )
                                    .child(Self::section("consent-channels-heading", "Channels", &theme))
                                    .child(form::hint(
                                        "consent-channels-hint",
                                        if needs_channels {
                                            "It can read and act only in the channels you choose."
                                        } else {
                                            "No channels needed for what you chose."
                                        },
                                        &theme,
                                    ))
                                    .child(channels)
                                    .child(Self::section("consent-expiry-heading", "Access lasts", &theme))
                                    .child(expiry)
                                    .children(self.problem.map(|p| {
                                        div()
                                            .id("consent-problem")
                                            .debug_selector(|| "consent-problem".into())
                                            .role(Role::Alert)
                                            .aria_label(p)
                                            .flex()
                                            .items_center()
                                            .gap(px(space::S1_5))
                                            .type_style(&typography::SMALL)
                                            .text_color(c.danger_text)
                                            .child(icon::icon(Icon::CircleAlert, c.danger))
                                            .child(p)
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .justify_end()
                                            .gap(px(space::S2))
                                            .pt(px(space::S2))
                                            .child(
                                                button("consent-cancel", "Cancel", ButtonStyle::Secondary, &self.cancel, &theme)
                                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ConsentEvent::Cancelled))),
                                            )
                                            .child(
                                                button("consent-grant", "Grant access", ButtonStyle::Primary, &self.grant, &theme)
                                                    .on_click(cx.listener(|v, _, w, cx| v.grant(w, cx))),
                                            ),
                                    ),
                            ),
                    ),
            )
    }
}
