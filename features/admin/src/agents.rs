//! Agents (§6.3 "Settings: workspace"): AI agents connected to the
//! workspace: what each does, where, who connected it, and whether it's
//! active or paused (Pause / Resume). "Open agent console" and "Connect an
//! agent" hand over to the agents feature (the shell opens them).
//!
//! Keys: "Open agent console", "Connect an agent", then each agent's Pause
//! or Resume.

use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString, Styled, Window, div,
    prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::initials;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, TypographyExt, typography};

use crate::model::{Admin, Swatch};
use crate::ui::{self, Tone};

/// What the page asks of the settings (which pass it to the shell).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentsEvent {
    OpenConsole,
    Connect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    pub name: SharedString,
    pub does: SharedString,
    pub channels: Vec<&'static str>,
    /// Who connected it (a person id).
    pub by: &'static str,
    pub since: SharedString,
    pub active: bool,
    colour: Swatch,
}

fn agents() -> Vec<Agent> {
    let agent = |name: &str, does: &str, channels, by, since: &str, active, colour| Agent {
        name: name.to_owned().into(),
        does: does.to_owned().into(),
        channels,
        by,
        since: since.to_owned().into(),
        active,
        colour,
    };
    vec![
        agent(
            "Release assistant",
            "Drafts release notes from merged changes and posts them for review.",
            vec!["deploys", "dev-ops"],
            "ada",
            "30 Nov",
            true,
            Swatch::Teal,
        ),
        agent(
            "Notes taker",
            "Summarises calls and long threads when asked.",
            vec!["general", "design"],
            "mei",
            "26 Nov",
            true,
            Swatch::Violet,
        ),
        agent(
            "Triage helper",
            "Tags new ideas and points out duplicates.",
            vec!["ideas"],
            "priya",
            "19 Nov",
            false,
            Swatch::Blue,
        ),
    ]
}

pub struct Agents {
    admin: Entity<Admin>,
    agents: Vec<Agent>,
    console: FocusHandle,
    connect: FocusHandle,
    toggles: Vec<FocusHandle>,
    scroll: ScrollHandle,
}

impl EventEmitter<AgentsEvent> for Agents {}

impl Focusable for Agents {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.console.clone()
    }
}

impl Agents {
    pub fn new(admin: Entity<Admin>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let agents = agents();
        Self {
            admin,
            toggles: agents
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            agents,
            console: cx.focus_handle().tab_stop(true),
            connect: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
        }
    }

    #[must_use]
    pub fn agents(&self) -> &[Agent] {
        &self.agents
    }

    /// Pauses agent `ix`, or resumes it.
    pub fn toggle(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(a) = self.agents.get_mut(ix) else {
            return;
        };
        a.active = !a.active;
        let (name, on) = (a.name.clone(), a.active);
        let state = |b: bool| if b { "Active" } else { "Paused" }.to_owned();
        self.admin.update(cx, |ad, cx| {
            ad.record(
                "Updated agent",
                &name,
                vec![("Status", state(!on), state(on))],
            );
            cx.notify();
        });
        cx.notify();
    }
}

impl Render for Agents {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let cards: Vec<_> = self
            .agents
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let by = mock::person_by_id(a.by);
                let channels = a
                    .channels
                    .iter()
                    .map(|c| format!("#{c}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let status = if a.active { "Active" } else { "Paused" };
                ui::card(&theme)
                    .id(("agent", i))
                    .role(Role::ListItem)
                    .aria_label(format!("{}, {status}: {}", a.name, a.does))
                    .p(px(space::S4))
                    .flex_row()
                    .items_start()
                    .gap(px(space::S3))
                    .child(
                        div()
                            .size(px(36.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::LG))
                            .bg(a.colour.color(&theme))
                            .text_color(c.text_on_avatar)
                            .type_style(&typography::BODY_STRONG)
                            .child(initials(&a.name, 2)),
                    )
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
                                    .items_center()
                                    .gap(px(space::S2))
                                    .child(
                                        div()
                                            .type_style(&typography::BODY_STRONG)
                                            .text_color(c.text_primary)
                                            .child(a.name.clone()),
                                    )
                                    .child(ui::status(
                                        status,
                                        if a.active { Tone::Good } else { Tone::Neutral },
                                        &theme,
                                    )),
                            )
                            .child(
                                div()
                                    .type_style(&typography::SMALL)
                                    .text_color(c.text_secondary)
                                    .child(a.does.clone()),
                            )
                            .child(ui::muted(
                                format!("In {channels} · connected by {} on {}", by.name, a.since),
                                &theme,
                            )),
                    )
                    .child(
                        button(
                            ("agent-toggle", i),
                            format!("{} {}", if a.active { "Pause" } else { "Resume" }, a.name),
                            ButtonStyle::Secondary,
                            &self.toggles[i],
                            &theme,
                        )
                        .compact()
                        .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| v.toggle(i, cx))),
                    )
            })
            .collect();
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(ui::title(
                "agents",
                "Agents",
                "AI agents connected to the workspace. They only see the channels they're in, and everything they post is labelled.",
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(space::S2))
                    .child(
                        button(
                            "open-agent-console",
                            "Open agent console",
                            ButtonStyle::Secondary,
                            &self.console,
                            &theme,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(AgentsEvent::OpenConsole))),
                    )
                    .child(
                        button(
                            "connect-agent",
                            "Connect an agent",
                            ButtonStyle::Primary,
                            &self.connect,
                            &theme,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(AgentsEvent::Connect))),
                    ),
            )
            .child(
                div()
                    .id("agent-list")
                    .role(Role::List)
                    .aria_label(format!("Connected agents, {}", self.agents.len()))
                    .flex()
                    .flex_col()
                    .gap(px(space::S3))
                    .children(cards),
            );
        div().size_full().flex().flex_col().child(
            screen::frame("admin.agents", "agents", cx)
                .empty(
                    Icon::Users,
                    "No agents yet",
                    "Connect an agent to put it to work.",
                )
                .denied("Agents need the Manage integrations permission. Ask a workspace admin.")
                .child(ui::body("agents-scroll", &self.scroll, content)),
        )
    }
}
