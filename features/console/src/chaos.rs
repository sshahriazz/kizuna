//! Chaos controls (§6.3 "System Console"): fault experiments that prove
//! the server heals itself: kill a channel process, partition a node, add
//! latency, drop messages.
//!
//! **Dev/staging only.** In production the experiments are replaced by an
//! explanation (the screen's frame shows "permission denied" for them).
//! The environment select demonstrates it.
//!
//! **Running.** **Run** asks first (an alert dialog; Cancel is the safe
//! default). A running experiment shows how long it has run and **Stop**;
//! each stops by itself after five minutes.
//!
//! **Keys.** The environment select, then each experiment's **Run** or
//! **Stop**.

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::*, px,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::select_button;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Shape, Slot, TriggerBounds};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::tokens::{Elevation, radius, space};
use kizuna_ui_kit::{ActiveTheme, Theme, TypographyExt, typography};

use crate::duration;
use crate::live::{self, Environment, Live};

/// Experiments stop by themselves after this many seconds.
pub const LIMIT: u64 = 300;

/// A fault the console can inject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Experiment {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    /// What it touches.
    pub blast: &'static str,
}

pub const EXPERIMENTS: [Experiment; 4] = [
    Experiment {
        id: "kill-channel",
        name: "Kill a random channel process",
        what: "Stops one ChannelActor without warning. Its supervisor should start it again within 50 ms.",
        blast: "One channel",
    },
    Experiment {
        id: "partition",
        name: "Partition a node",
        what: "Cuts node-b off from the other nodes. Its channels should move, and clients reconnect.",
        blast: "One node and its sessions",
    },
    Experiment {
        id: "latency",
        name: "Add 200 ms latency",
        what: "Delays every message between nodes by 200 ms.",
        blast: "Every node",
    },
    Experiment {
        id: "drop",
        name: "Drop 5% of messages",
        what: "Loses one message in twenty between nodes. Clients should resend them.",
        blast: "Every node",
    },
];

pub struct Chaos {
    live: Entity<Live>,
    /// When each experiment started (clock seconds), if running.
    running: [Option<u64>; EXPERIMENTS.len()],
    now: u64,
    run_buttons: Vec<FocusHandle>,
    env_button: FocusHandle,
    env_at: TriggerBounds,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Chaos {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.env_button.clone()
    }
}

impl Chaos {
    pub fn new(live: &Entity<Live>, cx: &mut Context<Self>) -> Self {
        let observed = cx.observe(live, |v, live, cx| {
            let (now, env) = {
                let l = live.read(cx);
                (l.now, l.environment)
            };
            v.now = now;
            for start in &mut v.running {
                // Production stops everything; the rest stop on time.
                if start.is_some_and(|s| !env.allows_chaos() || now >= s + LIMIT) {
                    *start = None;
                }
            }
            cx.notify();
        });
        Self {
            live: live.clone(),
            running: [None; EXPERIMENTS.len()],
            now: 0,
            run_buttons: EXPERIMENTS
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            env_button: cx.focus_handle().tab_stop(true),
            env_at: TriggerBounds::default(),
            menu: Slot::default(),
            dialog: Slot::default(),
            _subscriptions: vec![observed],
        }
    }

    #[must_use]
    pub fn environment(&self, cx: &App) -> Environment {
        self.live.read(cx).environment
    }

    /// Whether experiment `id` is running.
    #[must_use]
    pub fn is_running(&self, id: &str) -> bool {
        EXPERIMENTS
            .iter()
            .position(|e| e.id == id)
            .is_some_and(|i| self.running[i].is_some())
    }

    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Starts experiment `ix` without asking (the dialog asks first).
    pub fn start(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.environment(cx).allows_chaos() && ix < EXPERIMENTS.len() {
            self.running[ix] = Some(self.now);
            cx.notify();
        }
    }

    pub fn stop(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(r) = self.running.get_mut(ix) {
            *r = None;
            cx.notify();
        }
    }

    pub fn set_environment(&mut self, env: Environment, cx: &mut Context<Self>) {
        live::set_environment(&self.live, env, cx);
    }

    /// Asks before running experiment `ix`.
    pub fn ask_to_run(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let e = EXPERIMENTS[ix];
        let dialog = self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            move |window, cx| {
                let d = Dialog::new(
                    format!("Run \u{201c}{}\u{201d}?", e.name),
                    Shape::Centre,
                    cx,
                )
                .body(e.what)
                .body(format!(
                    "Affects: {}. It stops by itself after 5 minutes, or when you press Stop.",
                    e.blast.to_lowercase()
                ))
                .action(
                    DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary).initial(),
                    cx,
                )
                .action(
                    DialogAction::new("run", "Run experiment", ButtonStyle::Danger),
                    cx,
                )
                .alert();
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe(&dialog, move |v, _, e: &DialogEvent, cx| {
            let DialogEvent::Action(action) = e;
            if action == "run" {
                v.start(ix, cx);
            }
        });
        self.dialog.keep(acted);
    }

    fn open_env(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.environment(cx);
        let items = Environment::ALL
            .iter()
            .map(|e| MenuItem::new(e.id(), e.label()).checked(*e == current))
            .collect();
        let at = self.env_at.get();
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below("Environment", items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            v.menu.close(window, cx);
            if let Some(env) = Environment::ALL.into_iter().find(|e| e.id() == id.as_ref()) {
                v.set_environment(env, cx);
            }
        });
        self.menu.keep(picked);
    }

    fn card(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme.colors;
        let e = EXPERIMENTS[ix];
        let running = self.running[ix].map(|s| self.now.saturating_sub(s));
        let handle = &self.run_buttons[ix];
        let control = match running {
            Some(_) => button(
                ("chaos-stop", ix),
                format!("Stop {}", e.name.to_lowercase()),
                ButtonStyle::Secondary,
                handle,
                theme,
            )
            .on_click(cx.listener(move |v, _, _, cx| v.stop(ix, cx))),
            None => button(
                ("chaos-run", ix),
                format!("Run {}", e.name.to_lowercase()),
                ButtonStyle::Secondary,
                handle,
                theme,
            )
            .on_click(cx.listener(move |v, _, w, cx| v.ask_to_run(ix, w, cx))),
        };
        let id = e.id;
        div()
            .id(("experiment", ix))
            .debug_selector(move || format!("experiment-{id}"))
            .role(Role::ListItem)
            .aria_label(match running {
                Some(s) => format!("{}, running for {}", e.name, duration(s)),
                None => e.name.to_owned(),
            })
            .flex()
            .items_start()
            .gap(px(space::S4))
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .bg(c.bg_raised)
            .border_1()
            .border_color(if running.is_some() {
                c.warning
            } else {
                c.border_subtle
            })
            .shadow(theme.shadow(Elevation::Raised))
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
                            .child(div().type_style(&typography::BODY_STRONG).child(e.name))
                            .children(running.map(|s| {
                                div()
                                    .id(("chaos-running", ix))
                                    .debug_selector(move || format!("running-{id}"))
                                    .role(Role::Status)
                                    .aria_label(format!("Running for {}", duration(s)))
                                    .flex()
                                    .items_center()
                                    .gap(px(space::S1))
                                    .px(px(space::S2))
                                    .rounded_full()
                                    .bg(c.bg_hover)
                                    .type_style(&typography::CAPTION)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c.warning_text)
                                    .child(div().size(px(8.0)).rounded_full().bg(c.warning))
                                    .child(format!("Running · {}", duration(s)))
                            })),
                    )
                    .child(
                        div()
                            .type_style(&typography::SMALL)
                            .text_color(c.text_secondary)
                            .child(e.what),
                    )
                    .child(
                        div()
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(format!("Affects: {}", e.blast)),
                    ),
            )
            .child(control)
    }
}

impl Render for Chaos {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let env = self.environment(cx);
        let cards: Vec<_> = (0..EXPERIMENTS.len())
            .map(|i| self.card(i, &theme, cx).into_any_element())
            .collect();
        let running = self.running.iter().filter(|r| r.is_some()).count();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::header("chaos-heading", "Chaos controls", 2, &theme)
                    .when(running > 0, |d| {
                        d.child(
                            div()
                                .type_style(&typography::SMALL)
                                .text_color(c.warning_text)
                                .child(format!(
                                    "{running} experiment{} running",
                                    if running == 1 { "" } else { "s" }
                                )),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .child(
                                select_button(
                                    "chaos-environment",
                                    "Environment",
                                    env.label(),
                                    &self.env_button,
                                    &theme,
                                )
                                .compact()
                                .aria_expanded(self.menu.is_open())
                                .on_click(cx.listener(|v, _, w, cx| v.open_env(w, cx))),
                            )
                            .child(self.env_at.track()),
                    ),
            )
            .child(
                screen::frame("console.chaos", "chaos controls", cx)
                    .flex_1()
                    .min_h_0()
                    .denied(
                        "Chaos controls are only available in development and staging. \
                         This console is connected to production.",
                    )
                    .when(!env.allows_chaos(), |f| f.state(ScreenState::PermissionDenied))
                    .child(
                        div()
                            .id("chaos-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(space::S3))
                            .p(px(space::S4))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::S2))
                                    .type_style(&typography::SMALL)
                                    .text_color(c.text_secondary)
                                    .child(icon::icon(Icon::Info, c.accent_text))
                                    .child(format!(
                                        "Experiments run on {}. Each asks first, and stops by itself after 5 minutes.",
                                        env.label().to_lowercase()
                                    )),
                            )
                            .child(
                                div()
                                    .id("experiments")
                                    .role(Role::List)
                                    .aria_label("Experiments")
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S3))
                                    .children(cards),
                            ),
                    ),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
