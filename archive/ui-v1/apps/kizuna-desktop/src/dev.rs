//! The Developer menu (slices 1.10, 1.11), in the menu bar and under your
//! avatar on the rail:
//!
//! - **Go to a screen…** (⌘⌥O): every screen of the inventory, by area; type
//!   to filter, ↑ ↓, Enter goes there (`AppView::show_screen`).
//! - **Network**: what the simulated server does (`MockBackend`): normal,
//!   offline (posts wait in the outbox), high latency (1.5 s round trips)
//!   or flaky (every third command fails). **Restart server** drops the
//!   connection; the app reconnects with backoff once it is back (2.5 s).
//!   Screens, the status bar and screen readers follow.
//! - **Screen state**: *Follow the connection* (the default), or force
//!   loading, empty, populated, error, offline, reconnecting or permission
//!   denied on every screen at once (`ui-kit::screen::set_state`).
//! - **Sign-in outcome**: what the mock browser does after onboarding's
//!   "Sign in" (no browser opens): succeeds after 1.5 s (the default), is
//!   cancelled in the browser, fails (can't reach the identity server, the
//!   sign-in expired, the account is turned off) or never returns, so the
//!   screen keeps waiting (`kizuna_feature_onboarding::set_sign_in_outcome`).
//! - **Replay launch**: the launch screen again (slice 1.12), with the
//!   connection normal, slow (2.5 s late), stuck (never connects: "Taking
//!   longer than usual" after 5 s) or offline (the app opens at once).
//!   Retry keeps the pick; `--launch=<slow|stuck|offline>` picks it at start
//!   (`crate::launch::set_outcome`).

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, Menu, MenuItem as OsMenuItem, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, actions, div, px,
};
use kizuna_feature_onboarding::{Failure, SignInOutcome, set_sign_in_outcome, sign_in_outcome};

use crate::launch::{self, Outcome};
use kizuna_session::{Network, Simulation};
use kizuna_ui_kit::focus::Step;
use kizuna_ui_kit::list_item::{Density, list_item, row_heading};
use kizuna_ui_kit::menu::{ListBox, MenuItem};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::scroll::ContainScroll;
use kizuna_ui_kit::scroll::scrollbar;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{
    ActiveTheme, Shortcut, TextEditor, TextEditorEvent, shortcuts as registry, text,
};

actions!(
    developer,
    [
        /// Go to any screen of the inventory.
        GoToScreen,
        /// Show every screen loading.
        ShowLoading,
        /// Show every screen empty.
        ShowEmpty,
        /// Show every screen with its content.
        ShowPopulated,
        /// Show every screen failing to load.
        ShowError,
        /// Show every screen offline.
        ShowOffline,
        /// Show every screen reconnecting.
        ShowReconnecting,
        /// Show every screen without permission.
        ShowPermissionDenied,
        /// Screens follow the connection again.
        FollowConnection,
        /// Simulate a good network.
        NetworkNormal,
        /// Simulate no network.
        NetworkOffline,
        /// Simulate slow round trips.
        NetworkHighLatency,
        /// Simulate failing commands.
        NetworkFlaky,
        /// Simulate a server restart.
        RestartServer,
        /// Use up the posting allowance ("Slow down").
        HitRateLimit,
        /// The next sign-in succeeds.
        SignInSucceeds,
        /// The next sign-in is cancelled in the browser.
        SignInCancelled,
        /// The next sign-in can't reach the identity server.
        SignInUnreachable,
        /// The next sign-in expires.
        SignInExpired,
        /// The next sign-in finds the account turned off.
        SignInDisabled,
        /// The next sign-in never comes back from the browser.
        SignInNeverReturns,
        /// The launch screen again, connecting normally.
        ReplayLaunchNormal,
        /// The launch screen again, connecting 2.5 s late.
        ReplayLaunchSlow,
        /// The launch screen again, never connecting.
        ReplayLaunchStuck,
        /// The launch screen again, with no network.
        ReplayLaunchOffline
    ]
);

/// The action that replays the launch with `outcome` (handled by the window).
#[must_use]
pub fn replay_launch_action(outcome: Outcome) -> Box<dyn gpui::Action> {
    match outcome {
        Outcome::Normal => Box::new(ReplayLaunchNormal),
        Outcome::Slow => Box::new(ReplayLaunchSlow),
        Outcome::Stuck => Box::new(ReplayLaunchStuck),
        Outcome::Offline => Box::new(ReplayLaunchOffline),
    }
}

/// The launch outcome named `id` in your menu (`dev:launch:<id>`).
#[must_use]
pub fn launch_pick(id: &str) -> Option<Outcome> {
    let id = id.strip_prefix("dev:launch:")?;
    Outcome::ALL.into_iter().find(|o| o.id() == id)
}

/// Applies `simulation` to the app's session.
fn simulate(simulation: Simulation, cx: &mut App) {
    if let Some(session) = kizuna_session::session(cx) {
        session.update(cx, |s, cx| s.simulate(simulation, cx));
    }
}

const DEVELOPER: &str = "Developer";

#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    vec![Shortcut::new::<GoToScreen>(
        "dev.go-to-screen",
        "Go to a screen",
        DEVELOPER,
        "secondary-alt-o",
        None,
    )]
}

/// Shows every screen in `state` from the menu bar's actions.
pub fn install(cx: &mut App) {
    cx.on_action(|_: &ShowLoading, cx: &mut App| screen::set_state(ScreenState::Loading, cx));
    cx.on_action(|_: &ShowEmpty, cx: &mut App| screen::set_state(ScreenState::Empty, cx));
    cx.on_action(|_: &ShowPopulated, cx: &mut App| {
        screen::set_state(ScreenState::Populated, cx);
    });
    cx.on_action(|_: &ShowError, cx: &mut App| screen::set_state(ScreenState::Error, cx));
    cx.on_action(|_: &ShowOffline, cx: &mut App| screen::set_state(ScreenState::Offline, cx));
    cx.on_action(|_: &ShowReconnecting, cx: &mut App| {
        screen::set_state(ScreenState::Reconnecting, cx);
    });
    cx.on_action(|_: &ShowPermissionDenied, cx: &mut App| {
        screen::set_state(ScreenState::PermissionDenied, cx);
    });
    cx.on_action(|_: &FollowConnection, cx: &mut App| screen::follow_connection(cx));
    cx.on_action(|_: &NetworkNormal, cx: &mut App| {
        simulate(Simulation::Network(Network::Normal), cx);
    });
    cx.on_action(|_: &NetworkOffline, cx: &mut App| {
        simulate(Simulation::Network(Network::Offline), cx);
    });
    cx.on_action(|_: &NetworkHighLatency, cx: &mut App| {
        simulate(Simulation::Network(Network::HighLatency), cx);
    });
    cx.on_action(|_: &NetworkFlaky, cx: &mut App| {
        simulate(Simulation::Network(Network::Flaky), cx);
    });
    cx.on_action(|_: &RestartServer, cx: &mut App| simulate(Simulation::RestartServer, cx));
    cx.on_action(|_: &HitRateLimit, cx: &mut App| simulate(Simulation::RateLimit, cx));
    cx.on_action(|_: &SignInSucceeds, cx: &mut App| {
        set_sign_in_outcome(SignInOutcome::Succeed, cx);
    });
    cx.on_action(|_: &SignInCancelled, cx: &mut App| {
        set_sign_in_outcome(SignInOutcome::Cancel, cx);
    });
    cx.on_action(|_: &SignInUnreachable, cx: &mut App| {
        set_sign_in_outcome(SignInOutcome::Fail(Failure::Unreachable), cx);
    });
    cx.on_action(|_: &SignInExpired, cx: &mut App| {
        set_sign_in_outcome(SignInOutcome::Fail(Failure::Expired), cx);
    });
    cx.on_action(|_: &SignInDisabled, cx: &mut App| {
        set_sign_in_outcome(SignInOutcome::Fail(Failure::Disabled), cx);
    });
    cx.on_action(|_: &SignInNeverReturns, cx: &mut App| {
        set_sign_in_outcome(SignInOutcome::NeverReturns, cx);
    });
}

/// The menu bar's Developer menu.
#[must_use]
pub fn menu() -> Menu {
    Menu {
        name: "Developer".into(),
        items: vec![
            OsMenuItem::action("Go to a Screen…", GoToScreen),
            OsMenuItem::separator(),
            OsMenuItem::submenu(Menu {
                name: "Network".into(),
                items: vec![
                    OsMenuItem::action("Normal", NetworkNormal),
                    OsMenuItem::action("Offline", NetworkOffline),
                    OsMenuItem::action("High Latency", NetworkHighLatency),
                    OsMenuItem::action("Flaky (1 in 3 Commands Fail)", NetworkFlaky),
                ],
                disabled: false,
            }),
            OsMenuItem::action("Restart Server", RestartServer),
            OsMenuItem::action("Hit the Rate Limit", HitRateLimit),
            OsMenuItem::separator(),
            OsMenuItem::submenu(Menu {
                name: "Screen State".into(),
                items: vec![
                    OsMenuItem::action("Follow the Connection", FollowConnection),
                    OsMenuItem::separator(),
                    OsMenuItem::action("Loading", ShowLoading),
                    OsMenuItem::action("Empty", ShowEmpty),
                    OsMenuItem::action("Populated", ShowPopulated),
                    OsMenuItem::action("Error", ShowError),
                    OsMenuItem::action("Offline", ShowOffline),
                    OsMenuItem::action("Reconnecting", ShowReconnecting),
                    OsMenuItem::action("Permission Denied", ShowPermissionDenied),
                ],
                disabled: false,
            }),
            OsMenuItem::submenu(Menu {
                name: "Sign-in Outcome".into(),
                items: vec![
                    OsMenuItem::action("Succeeds (after 1.5 s)", SignInSucceeds),
                    OsMenuItem::action("Cancelled in the Browser", SignInCancelled),
                    OsMenuItem::separator(),
                    OsMenuItem::action("Fails: Can't Reach the Identity Server", SignInUnreachable),
                    OsMenuItem::action("Fails: the Sign-in Expired", SignInExpired),
                    OsMenuItem::action("Fails: the Account Is Turned Off", SignInDisabled),
                    OsMenuItem::separator(),
                    OsMenuItem::action("Never Returns (Keeps Waiting)", SignInNeverReturns),
                ],
                disabled: false,
            }),
            OsMenuItem::submenu(Menu {
                name: "Replay Launch".into(),
                items: vec![
                    OsMenuItem::action("Normal", ReplayLaunchNormal),
                    OsMenuItem::action("Slow (2.5 s Late)", ReplayLaunchSlow),
                    OsMenuItem::action("Stuck (Never Connects)", ReplayLaunchStuck),
                    OsMenuItem::action("Offline", ReplayLaunchOffline),
                ],
                disabled: false,
            }),
        ],
        disabled: false,
    }
}

/// The Developer items of your menu on the rail (ids `dev:…`).
#[must_use]
pub fn menu_items(cx: &App) -> Vec<MenuItem> {
    let now = screen::state(cx);
    let forced = screen::forced(cx);
    let network = kizuna_session::session(cx).map(|s| s.read(cx).network());
    // A real server: the network is the real one (only the posting limit,
    // still the simulated server's, can be hit).
    let live = kizuna_session::session(cx).is_some_and(|s| s.read(cx).is_live());
    let sign_in = sign_in_outcome(cx);
    let launch_now = launch::outcome(cx);
    let mut states =
        vec![MenuItem::new("dev:state:follow", "Follow the connection").checked(forced.is_none())];
    states.extend(ScreenState::ALL.iter().map(|s| {
        MenuItem::new(format!("dev:state:{}", s.id()), s.label())
            .checked(forced == Some(*s))
            .group("Force")
    }));
    vec![
        MenuItem::new("dev:screens", "Go to a screen…")
            .keys(registry::display(cx, "dev.go-to-screen"))
            .group(DEVELOPER),
        MenuItem::new("dev:network", "Network")
            .detail(if live {
                "The real one"
            } else {
                network.unwrap_or_default().label()
            })
            .group(DEVELOPER)
            .disabled(live)
            .submenu(
                Network::ALL
                    .iter()
                    .map(|n| {
                        MenuItem::new(format!("dev:network:{}", n.id()), n.label())
                            .checked(network == Some(*n))
                    })
                    .collect(),
            ),
        MenuItem::new("dev:restart", "Restart server")
            .group(DEVELOPER)
            .disabled(live),
        MenuItem::new("dev:rate-limit", "Hit the rate limit").group(DEVELOPER),
        MenuItem::new("dev:state", "Screen state")
            .detail(if forced.is_some() {
                now.label()
            } else {
                "Following the connection"
            })
            .group(DEVELOPER)
            .submenu(states),
        MenuItem::new("dev:sign-in", "Sign-in outcome")
            .detail(sign_in.label())
            .group(DEVELOPER)
            .submenu(
                SignInOutcome::ALL
                    .iter()
                    .map(|o| {
                        MenuItem::new(format!("dev:sign-in:{}", o.id()), o.label())
                            .checked(sign_in == *o)
                    })
                    .collect(),
            ),
        MenuItem::new("dev:launch", "Replay launch")
            .detail(launch_now.label())
            .group(DEVELOPER)
            .submenu(
                Outcome::ALL
                    .iter()
                    .map(|o| {
                        MenuItem::new(format!("dev:launch:{}", o.id()), o.label())
                            .checked(launch_now == *o)
                    })
                    .collect(),
            ),
    ]
}

/// Applies a Developer pick from your menu; false if `id` isn't one.
pub fn pick(id: &str, cx: &mut App) -> bool {
    if id == "dev:restart" {
        simulate(Simulation::RestartServer, cx);
    } else if id == "dev:rate-limit" {
        simulate(Simulation::RateLimit, cx);
    } else if id == "dev:state:follow" {
        screen::follow_connection(cx);
    } else if let Some(state) = id.strip_prefix("dev:state:") {
        if let Some(s) = ScreenState::ALL.iter().find(|s| s.id() == state) {
            screen::set_state(*s, cx);
        }
    } else if let Some(outcome) = id.strip_prefix("dev:sign-in:") {
        if let Some(o) = SignInOutcome::ALL.iter().find(|o| o.id() == outcome) {
            set_sign_in_outcome(*o, cx);
        }
    } else if let Some(network) = id.strip_prefix("dev:network:") {
        if let Some(n) = Network::ALL.iter().find(|n| n.id() == network) {
            simulate(Simulation::Network(*n), cx);
        }
    } else {
        return false;
    }
    true
}

// ── "Go to a screen" ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenPickerEvent {
    Go(&'static str),
}

/// Every screen, by area: type to filter, ↑ ↓, Enter goes there.
pub struct ScreenPicker {
    field: Entity<TextEditor>,
    options: ListBox,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ScreenPickerEvent> for ScreenPicker {}

impl Focusable for ScreenPicker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).focus_handle().clone()
    }
}

impl ScreenPicker {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Screen", cx)
                .placeholder("Find a screen")
                .pass_arrows()
        });
        let typed = cx.subscribe_in(
            &field,
            window,
            |view, field, event: &TextEditorEvent, _, cx| match event {
                TextEditorEvent::Changed => {
                    let query = field.read(cx).editor().plain_text();
                    view.options.set_query(&query);
                    cx.notify();
                }
                TextEditorEvent::Submit => view.go(cx),
            },
        );
        let items = crate::screens::all()
            .into_iter()
            .map(|s| {
                MenuItem::new(s.id, s.name)
                    .detail(format!("{} · {}", s.place.label(), s.path))
                    .group(s.area)
            })
            .collect();
        Self {
            field,
            options: ListBox::new(items, ""),
            _subscriptions: vec![typed],
        }
    }

    /// The highlighted screen's id.
    #[must_use]
    pub fn active(&self) -> Option<&'static str> {
        let id = self.options.active()?.id.clone();
        crate::screens::by_id(&id).map(|s| s.id)
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.active() {
            cx.emit(ScreenPickerEvent::Go(id));
        }
    }
}

impl Render for ScreenPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let active = self.options.active_pos();
        let mut rows = Vec::new();
        let mut group = None;
        for (pos, item) in self.options.shown().enumerate() {
            if item.group != group {
                group.clone_from(&item.group);
                rows.push(
                    row_heading(
                        ("screen-group", pos),
                        item.group.clone().unwrap_or_default(),
                        3,
                        Density::Tall,
                        &theme,
                    )
                    .into_any_element(),
                );
            }
            let id = item.id.clone();
            let on = pos == active;
            rows.push(
                // Focus stays in the field: the highlighted screen is the
                // current row (and the one Enter picks).
                list_item(
                    ("screen-option", pos),
                    Role::ListBoxOption,
                    item.label.clone(),
                )
                .density(Density::Tall)
                .debug_selector(move || format!("screen-option-{pos}"))
                .current(on)
                .aria_selected(on)
                .on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(s) = crate::screens::by_id(&id) {
                        cx.emit(ScreenPickerEvent::Go(s.id));
                    }
                }))
                .child(text::two_lines(
                    item.label.clone(),
                    item.detail.clone().unwrap_or_default(),
                    &theme,
                ))
                .into_any_element(),
            );
        }
        div()
            .id("screen-picker")
            .debug_selector(|| "screen-picker".into())
            .w(px(520.0))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .on_action(cx.listener(|v, _: &MoveDown, _, cx| {
                v.options.step(Step::Next);
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &MoveUp, _, cx| {
                v.options.step(Step::Prev);
                cx.notify();
            }))
            .child(self.field.clone())
            .child(
                div()
                    .relative()
                    .h(px(360.0))
                    .child(
                        div()
                            .id("screens")
                            .debug_selector(|| "screens".into())
                            .role(Role::ListBox)
                            .aria_label("Screens")
                            .size_full()
                            .overflow_y_scroll()
                            // ↑ ↓ bring the highlighted screen into view.
                            .track_scroll(self.options.scroll_handle())
                            .contain_scroll(self.options.scroll_handle())
                            .flex()
                            .flex_col()
                            .children(rows),
                    )
                    .child(scrollbar("screens-scrollbar", self.options.scroll_handle())),
            )
    }
}
