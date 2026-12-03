//! Kill switch (§6.3 "Agents"): **Stop all agents** stops every agent at
//! once (after a confirmation: Cancel is the safe default); a banner then
//! says "All agents are stopped" with **Resume agents**. Below, a pause
//! switch per connected agent stops just that one.
//!
//! **Keys.** **Stop all agents** (or **Resume agents**: the same place),
//! then each agent's switch (Space flips it).

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Shape, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::status::{Severity, banner};
use kizuna_ui_kit::tokens::{Elevation, radius, space};
use kizuna_ui_kit::{ActiveTheme, TypographyExt, form, typography};

use crate::model::Agents;

pub struct KillSwitch {
    model: Entity<Agents>,
    /// **Stop all agents**, and **Resume agents** in its place.
    main: FocusHandle,
    switches: Vec<FocusHandle>,
    dialog: Slot<Dialog>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for KillSwitch {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.main.clone()
    }
}

impl KillSwitch {
    pub fn new(model: &Entity<Agents>, cx: &mut Context<Self>) -> Self {
        let observed = cx.observe(model, |_, _, cx| cx.notify());
        Self {
            model: model.clone(),
            main: cx.focus_handle().tab_stop(true),
            switches: Vec::new(),
            dialog: Slot::default(),
            _subscriptions: vec![observed],
        }
    }

    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    /// Asks, then stops every agent.
    pub fn ask_to_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            |window, cx| {
                let d = Dialog::new("Stop all agents?", Shape::Centre, cx)
                    .body("Every agent stops at once: no posts, reactions or reads until someone resumes them.")
                    .body("Requests waiting for approval stay waiting.")
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary).initial(),
                        cx,
                    )
                    .action(
                        DialogAction::new("stop", "Stop all agents", ButtonStyle::Danger),
                        cx,
                    )
                    .alert();
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe(&dialog, |v, _, e: &DialogEvent, cx| {
            let DialogEvent::Action(action) = e;
            if action == "stop" {
                v.model.update(cx, |m, cx| m.stop_all(cx));
            }
        });
        self.dialog.keep(acted);
    }

    pub fn resume(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.resume_all(cx));
    }
}

impl Render for KillSwitch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let (stopped, agents): (bool, Vec<(SharedString, SharedString, bool)>) = {
            let m = self.model.read(cx);
            (
                m.stopped(),
                m.connected()
                    .iter()
                    .map(|a| (a.agent.name.clone(), a.agent.maker.clone(), a.paused))
                    .collect(),
            )
        };
        while self.switches.len() < agents.len() {
            let h = cx.focus_handle().tab_stop(true);
            self.switches.push(h);
        }
        let rows: Vec<_> = agents
            .iter()
            .enumerate()
            .map(|(i, (name, maker, paused))| {
                let who = name.clone();
                let on = *paused;
                div()
                    .id(("agent-pause", i))
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{name}, {}",
                        if stopped {
                            "stopped"
                        } else if on {
                            "paused"
                        } else {
                            "running"
                        }
                    ))
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .py(px(space::S2))
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .type_style(&typography::BODY_STRONG)
                                    .child(name.clone()),
                            )
                            .child(
                                div()
                                    .type_style(&typography::CAPTION)
                                    .text_color(c.text_muted)
                                    .child(format!(
                                        "by {maker} · {}",
                                        if stopped {
                                            "Stopped with all agents"
                                        } else if on {
                                            "Paused"
                                        } else {
                                            "Running"
                                        }
                                    )),
                            ),
                    )
                    .child(
                        switch(("pause", i), format!("Pause {name}"), on, &self.switches[i])
                            .on_click(cx.listener(move |v, _, _, cx| {
                                let who = who.clone();
                                v.model.update(cx, |m, cx| m.set_paused(&who, !on, cx));
                            })),
                    )
            })
            .collect();
        let main = if stopped {
            div()
                .flex()
                .flex_col()
                .child(
                    banner(
                        "agents-stopped",
                        Severity::Danger,
                        "All agents are stopped",
                        &theme,
                    )
                    .debug_selector(|| "agents-stopped".into())
                    .child(
                        button(
                            "agents-resume",
                            "Resume agents",
                            ButtonStyle::Secondary,
                            &self.main,
                            &theme,
                        )
                        .compact()
                        .on_click(cx.listener(|v, _, _, cx| v.resume(cx))),
                    ),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(space::S4))
                .p(px(space::S4))
                .rounded(px(radius::LG))
                .bg(c.bg_raised)
                .border_1()
                .border_color(c.danger)
                .shadow(theme.shadow(Elevation::Raised))
                .child(icon::icon(Icon::CircleAlert, c.danger).size(px(icon::MEDIUM)))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(space::S1))
                        .child(div().type_style(&typography::BODY_STRONG).child("Stop every agent now"))
                        .child(
                            div()
                                .type_style(&typography::SMALL)
                                .text_color(c.text_secondary)
                                .child("For when an agent misbehaves. Nothing they started finishes; you can resume them later."),
                        ),
                )
                .child(
                    button("agents-stop", "Stop all agents", ButtonStyle::Danger, &self.main, &theme)
                        .on_click(cx.listener(|v, _, w, cx| v.ask_to_stop(w, cx))),
                )
                .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(screen::header("kill-heading", "Kill switch", 2, &theme))
            .child(
                screen::frame("agents.kill-switch", "agents", cx)
                    .flex_1()
                    .min_h_0()
                    .denied("The kill switch is for workspace admins. Ask a workspace admin.")
                    .child(
                        div()
                            .id("kill-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .max_w(px(720.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S4))
                                    .p(px(space::S4))
                                    .child(main)
                                    .child(
                                        div()
                                            .id("pause-heading")
                                            .role(Role::Heading)
                                            .aria_level(3)
                                            .aria_label("Pause one agent")
                                            .type_style(&typography::BODY_STRONG)
                                            .child("Pause one agent"),
                                    )
                                    .child(form::hint(
                                        "pause-hint",
                                        "A paused agent keeps its access but does nothing until you turn it back on.",
                                        &theme,
                                    ))
                                    .child(
                                        div()
                                            .id("agent-switches")
                                            .role(Role::List)
                                            .aria_label("Agents")
                                            .flex()
                                            .flex_col()
                                            .children(rows),
                                    ),
                            ),
                    ),
            )
            .children(self.dialog.render())
    }
}
