//! Onboarding (slice 1.10, mock): the screens before the shell.
//!
//! 1. **Server picker:** the app's name, the servers it knows (with whether
//!    each answers), and a field to add one.
//! 2. **Log in:** username and PIN. Five wrong PINs lock the account.
//! 3. **Sign up:** username, PIN and confirm PIN, with the PIN's rules
//!    ticking as you type.
//! 4. **Locked-out notice:** why, and a countdown until you can try again.
//! 5. **First run:** create a workspace or join one with an invite.
//!
//! All keyboard: Tab between fields, Enter submits, Esc goes back a step.
//! Mock only: no account exists anywhere; any username logs in with the
//! PIN [`MOCK_PIN`] (the form says so). Fake auth never touches real data.

use std::time::Duration;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Task, Window, div, prelude::*, px,
};
use kizuna_client_core::mock::{self, Health};
use kizuna_client_core::rules;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen::{self, Place, ScreenInfo, frame};
use kizuna_ui_kit::status::error_state;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, Dismiss, FocusGlow, FocusNext, FocusPrev, TextEditor, TextEditorEvent, Theme,
    TypographyExt, a11y, form, typography,
};

/// The PIN every mock account takes.
pub const MOCK_PIN: &str = "402917";

/// The onboarding screens, in the inventory's order.
pub const SCREENS: [ScreenInfo; 5] = [
    ScreenInfo {
        id: "onboarding.server-picker",
        name: "Server picker",
        area: "Onboarding",
        place: Place::Window,
        covers: &["Splash / server picker"],
        path: "Your avatar (rail) → Sign out → Sign out",
    },
    ScreenInfo {
        id: "onboarding.sign-up",
        name: "Sign up",
        area: "Onboarding",
        place: Place::Window,
        covers: &[
            "Sign up",
            "Sign up › username",
            "Sign up › PIN",
            "Sign up › confirm PIN",
            "Sign up › strength rules",
        ],
        path: "Server picker → Continue → Create an account",
    },
    ScreenInfo {
        id: "onboarding.log-in",
        name: "Log in",
        area: "Onboarding",
        place: Place::Window,
        covers: &["Log in"],
        path: "Server picker → Continue",
    },
    ScreenInfo {
        id: "onboarding.locked-out",
        name: "Locked-out notice",
        area: "Onboarding",
        place: Place::Window,
        covers: &["Locked-out notice"],
        path: "Log in → five wrong PINs",
    },
    ScreenInfo {
        id: "onboarding.first-run",
        name: "Create or join a workspace",
        area: "Onboarding",
        place: Place::Window,
        covers: &["First-run \"create or join workspace\""],
        path: "Log in → right PIN",
    },
];

/// Where onboarding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    ServerPicker,
    LogIn,
    SignUp,
    LockedOut,
    FirstRun,
}

impl Step {
    pub const ALL: [Self; 5] = [
        Self::ServerPicker,
        Self::LogIn,
        Self::SignUp,
        Self::LockedOut,
        Self::FirstRun,
    ];

    /// This step's entry in [`SCREENS`].
    #[must_use]
    pub fn screen(self) -> &'static ScreenInfo {
        let id = match self {
            Self::ServerPicker => "onboarding.server-picker",
            Self::LogIn => "onboarding.log-in",
            Self::SignUp => "onboarding.sign-up",
            Self::LockedOut => "onboarding.locked-out",
            Self::FirstRun => "onboarding.first-run",
        };
        SCREENS
            .iter()
            .find(|s| s.id == id)
            .expect("every step is a screen")
    }

    /// Esc: the step before.
    fn back(self) -> Option<Self> {
        match self {
            Self::ServerPicker => None,
            Self::LogIn | Self::SignUp | Self::LockedOut => Some(Self::ServerPicker),
            Self::FirstRun => Some(Self::LogIn),
        }
    }
}

/// What onboarding tells the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnboardingEvent {
    /// Finished: open the shell (with this workspace).
    Done { workspace: SharedString },
    /// Esc while adding a workspace from the shell: back to it.
    Cancel,
}

/// A server in the picker.
#[derive(Debug, Clone)]
struct ServerRow {
    name: SharedString,
    url: SharedString,
    /// `None`: not checked yet (just added).
    health: Option<Health>,
}

impl ServerRow {
    fn health_text(&self) -> String {
        match self.health {
            Some(Health::Reachable { rtt_ms }) => format!("Reachable · {rtt_ms} ms"),
            Some(Health::Unreachable) => "Not reachable".into(),
            None => "Not checked yet".into(),
        }
    }
}

pub struct Onboarding {
    step: Step,
    /// Opened from the shell's rail to add a workspace (Esc cancels).
    adding: bool,
    /// Focus the step's first control once it is drawn.
    enter: bool,
    root: FocusHandle,
    // server picker
    servers: Vec<ServerRow>,
    server_list: RovingList,
    server: usize,
    server_error: Option<SharedString>,
    add_server: Entity<TextEditor>,
    add_button: FocusHandle,
    continue_button: FocusHandle,
    // log in
    login_user: Entity<TextEditor>,
    login_pin: Entity<TextEditor>,
    login_button: FocusHandle,
    to_signup: FocusHandle,
    attempts: u32,
    login_error: Option<SharedString>,
    // sign up
    signup_user: Entity<TextEditor>,
    signup_pin: Entity<TextEditor>,
    signup_confirm: Entity<TextEditor>,
    signup_button: FocusHandle,
    to_login: FocusHandle,
    // locked out
    remaining: u64,
    locked_back: FocusHandle,
    _ticking: Option<Task<()>>,
    // first run
    workspace_name: Entity<TextEditor>,
    create_button: FocusHandle,
    invite: Entity<TextEditor>,
    join_button: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OnboardingEvent> for Onboarding {}

impl Focusable for Onboarding {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

fn field(
    cx: &mut Context<Onboarding>,
    make: impl FnOnce(&mut Context<TextEditor>) -> TextEditor,
) -> Entity<TextEditor> {
    cx.new(make)
}

fn text(field: &Entity<TextEditor>, cx: &App) -> String {
    field.read(cx).editor().plain_text().trim().to_owned()
}

fn set_error(field: &Entity<TextEditor>, error: Option<&str>, cx: &mut App) {
    field.update(cx, |f, cx| {
        f.set_error(error.map(|e| e.to_owned().into()), cx)
    });
}

impl Onboarding {
    /// Onboarding at its first step.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::at(Step::ServerPicker, window, cx)
    }

    /// Onboarding at `step` (the screen list and snapshots open each one).
    pub fn at(step: Step, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let servers: Vec<ServerRow> = mock::SERVERS
            .iter()
            .map(|s| ServerRow {
                name: s.name.into(),
                url: s.url.into(),
                health: Some(s.health),
            })
            .collect();
        let mut server_list =
            RovingList::new(servers.iter().map(|s| s.name.clone()).collect(), false, cx);
        server_list.select(0);
        let add_server = field(cx, |cx| {
            TextEditor::single_line("Server address", cx).placeholder("https://chat.example.org")
        });
        let login_user = field(cx, |cx| {
            TextEditor::single_line("Username", cx).placeholder("e.g. mei.chen")
        });
        let login_pin = field(cx, |cx| TextEditor::secret("PIN", cx));
        let signup_user = field(cx, |cx| {
            TextEditor::single_line("Username", cx).placeholder("e.g. mei.chen")
        });
        let signup_pin = field(cx, |cx| TextEditor::secret("PIN", cx));
        let signup_confirm = field(cx, |cx| TextEditor::secret("Confirm PIN", cx));
        let workspace_name = field(cx, |cx| {
            TextEditor::single_line("Workspace name", cx).placeholder("e.g. Design guild")
        });
        let invite = field(cx, |cx| {
            TextEditor::single_line("Invite link or code", cx)
                .placeholder("https://chat.example.org/invite/8XK2-PQ7M")
        });

        let mut subscriptions = Vec::new();
        let mut on_submit =
            |field: &Entity<TextEditor>, f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                subscriptions.push(cx.subscribe_in(
                    field,
                    window,
                    move |view, _, event: &TextEditorEvent, window, cx| match event {
                        TextEditorEvent::Submit => f(view, window, cx),
                        // Rules and errors follow the typing.
                        TextEditorEvent::Changed => cx.notify(),
                    },
                ));
            };
        on_submit(&add_server, Self::add_server);
        on_submit(&login_user, Self::log_in);
        on_submit(&login_pin, Self::log_in);
        on_submit(&signup_user, Self::sign_up);
        on_submit(&signup_pin, Self::sign_up);
        on_submit(&signup_confirm, Self::sign_up);
        on_submit(&workspace_name, Self::create_workspace);
        on_submit(&invite, Self::join_workspace);
        subscriptions.push(kizuna_ui_kit::theme::follow_system_appearance(window, cx));
        subscriptions.push(a11y::follow(window, cx));

        let mut view = Self {
            step,
            adding: false,
            enter: true,
            root: cx.focus_handle(),
            servers,
            server_list,
            server: 0,
            server_error: None,
            add_server,
            add_button: stop(cx),
            continue_button: stop(cx),
            login_user,
            login_pin,
            login_button: stop(cx),
            to_signup: stop(cx),
            attempts: 0,
            login_error: None,
            signup_user,
            signup_pin,
            signup_confirm,
            signup_button: stop(cx),
            to_login: stop(cx),
            remaining: 0,
            locked_back: stop(cx),
            _ticking: None,
            workspace_name,
            create_button: stop(cx),
            invite,
            join_button: stop(cx),
            _subscriptions: subscriptions,
        };
        if step == Step::LockedOut {
            view.lock(cx);
        }
        view
    }

    /// Create or join another workspace, from the shell (Esc cancels).
    pub fn adding_workspace(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut view = Self::at(Step::FirstRun, window, cx);
        view.adding = true;
        view
    }

    #[must_use]
    pub fn step(&self) -> Step {
        self.step
    }

    /// Seconds left of a lockout.
    #[must_use]
    pub fn remaining(&self) -> u64 {
        self.remaining
    }

    /// Goes to `step` and focuses its first control once drawn.
    pub fn go(&mut self, step: Step, _: &mut Window, cx: &mut Context<Self>) {
        self.step = step;
        self.enter = true;
        self.server_error = None;
        self.login_error = None;
        cx.notify();
    }

    fn first_control(&self, cx: &App) -> FocusHandle {
        match self.step {
            Step::ServerPicker => self.server_list.handle(self.server_list.active()),
            Step::LogIn => self.login_user.read(cx).focus_handle().clone(),
            Step::SignUp => self.signup_user.read(cx).focus_handle().clone(),
            Step::LockedOut => self.locked_back.clone(),
            Step::FirstRun => self.workspace_name.read(cx).focus_handle().clone(),
        }
    }

    // ── server picker ───────────────────────────────────────────────────

    fn add_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = text(&self.add_server, cx);
        let host = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .map(|rest| rest.split(['/', ':']).next().unwrap_or_default())
            .unwrap_or_default();
        if host.is_empty() || !host.contains('.') && host != "localhost" {
            set_error(
                &self.add_server,
                Some("Enter the server's full address, starting with https://"),
                cx,
            );
            return;
        }
        set_error(&self.add_server, None, cx);
        self.servers.push(ServerRow {
            name: host.to_owned().into(),
            url: url.into(),
            health: None,
        });
        self.server_list = RovingList::new(
            self.servers.iter().map(|s| s.name.clone()).collect(),
            false,
            cx,
        );
        self.server = self.servers.len() - 1;
        self.server_list.focus(self.server, window, cx);
        self.add_server
            .update(cx, |f, cx| f.update_editor(cx, |e| e.clear()));
        cx.notify();
    }

    fn continue_with_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = &self.servers[self.server];
        if row.health == Some(Health::Unreachable) {
            self.server_error = Some(
                format!(
                    "Can't reach {}. Pick another server, or check the address.",
                    row.url
                )
                .into(),
            );
            cx.notify();
            return;
        }
        self.go(Step::LogIn, window, cx);
    }

    // ── log in ──────────────────────────────────────────────────────────

    fn log_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let user = text(&self.login_user, cx);
        let pin = text(&self.login_pin, cx);
        let user_error = rules::username_problem(&user);
        set_error(&self.login_user, user_error, cx);
        let pin_error = (!rules::pin_rules(&pin)[0].met).then_some("Enter your 6 to 8 digit PIN.");
        set_error(&self.login_pin, pin_error, cx);
        if user_error.is_some() || pin_error.is_some() {
            self.login_error = None;
            cx.notify();
            return;
        }
        if pin == MOCK_PIN {
            self.attempts = 0;
            self.go(Step::FirstRun, window, cx);
            return;
        }
        self.attempts += 1;
        self.login_pin
            .update(cx, |f, cx| f.update_editor(cx, |e| e.clear()));
        if self.attempts >= rules::MAX_ATTEMPTS {
            self.attempts = 0;
            self.lock(cx);
            self.go(Step::LockedOut, window, cx);
        } else {
            let left = rules::MAX_ATTEMPTS - self.attempts;
            let tries = if left == 1 { "try" } else { "tries" };
            self.login_error = Some(
                format!(
                    "That username and PIN don't match. {left} {tries} left before a 15-minute lock."
                )
                .into(),
            );
            cx.notify();
        }
    }

    /// Starts the lockout countdown.
    fn lock(&mut self, cx: &mut Context<Self>) {
        self.remaining = rules::LOCKOUT_SECS;
        self._ticking = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let done = this
                    .update(cx, |view, cx| {
                        view.remaining = view.remaining.saturating_sub(1);
                        cx.notify();
                        view.remaining == 0
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
            // Over: back to logging in.
            this.update(cx, |view, cx| {
                view.step = Step::LogIn;
                view.enter = true;
                cx.notify();
            })
            .ok();
        }));
    }

    // ── sign up ─────────────────────────────────────────────────────────

    fn sign_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let user = text(&self.signup_user, cx);
        let pin = text(&self.signup_pin, cx);
        let confirm = text(&self.signup_confirm, cx);
        let user_error = rules::username_problem(&user);
        set_error(&self.signup_user, user_error, cx);
        let pin_error = (!rules::pin_ok(&pin)).then_some("The PIN doesn't meet the rules below.");
        set_error(&self.signup_pin, pin_error, cx);
        let confirm_error = (confirm != pin).then_some("The two PINs don't match.");
        set_error(&self.signup_confirm, confirm_error, cx);
        if user_error.is_none() && pin_error.is_none() && confirm_error.is_none() {
            self.go(Step::FirstRun, window, cx);
        }
    }

    // ── first run ───────────────────────────────────────────────────────

    fn create_workspace(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let name = text(&self.workspace_name, cx);
        let error = if name.is_empty() {
            Some("Give the workspace a name.")
        } else if name.chars().count() > 64 {
            Some("Use at most 64 characters.")
        } else {
            None
        };
        set_error(&self.workspace_name, error, cx);
        if error.is_none() {
            cx.emit(OnboardingEvent::Done {
                workspace: name.into(),
            });
        }
    }

    fn join_workspace(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let invite = text(&self.invite, cx);
        let code = invite.rsplit('/').next().unwrap_or_default();
        let ok = code.chars().filter(char::is_ascii_alphanumeric).count() >= 8
            && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        set_error(
            &self.invite,
            (!ok).then_some("Paste the whole invite link, or its 8-character code."),
            cx,
        );
        if ok {
            cx.emit(OnboardingEvent::Done {
                workspace: "Guest workspace".into(),
            });
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.adding {
            cx.emit(OnboardingEvent::Cancel);
            return;
        }
        match self.step.back() {
            Some(step) => self.go(step, window, cx),
            None => cx.propagate(),
        }
    }

    /// What has focus, for tests: `"field:Username"`, `"option:Team server"`.
    #[must_use]
    pub fn focused_name(&self, window: &Window, cx: &App) -> Option<SharedString> {
        focus::focused_name(window, cx)
    }

    // ── screens ─────────────────────────────────────────────────────────

    fn server_picker(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let rows = self.servers.iter().enumerate().map(|(i, row)| {
            let selected = i == self.server;
            let health = row.health_text();
            let tone = match row.health {
                Some(Health::Reachable { .. }) => c.success_text,
                Some(Health::Unreachable) => c.danger_text,
                None => c.text_muted,
            };
            div()
                .id(("server", i))
                .track_focus(&self.server_list.handle(i))
                .role(Role::ListBoxOption)
                .aria_label(format!("{}, {}, {health}", row.name, row.url))
                .aria_selected(selected)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(self.servers.len())
                .flex()
                .items_center()
                .gap(px(space::S3))
                .p(px(space::S3))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(if selected {
                    c.accent_solid
                } else {
                    c.border_subtle
                })
                .when(selected, |d| d.bg(c.accent_subtle))
                .hover(move |s| {
                    s.bg(if selected {
                        c.accent_subtle
                    } else {
                        c.bg_hover
                    })
                })
                .focus_glow(theme)
                .cursor_pointer()
                // Enter (a keyboard click) or a double click continues.
                .on_click(
                    cx.listener(move |view, event: &gpui::ClickEvent, window, cx| {
                        view.server = i;
                        view.server_error = None;
                        let go = match event {
                            gpui::ClickEvent::Keyboard(_) => true,
                            gpui::ClickEvent::Mouse(m) => m.up.click_count > 1,
                            gpui::ClickEvent::Touch(_) => false,
                        };
                        if go {
                            view.continue_with_server(window, cx);
                        }
                        cx.notify();
                    }),
                )
                .child(kizuna_ui_kit::icon::icon(Icon::Monitor, c.text_secondary))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .type_style(&typography::BODY_STRONG)
                                .child(row.name.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .type_style(&typography::SMALL)
                                .text_color(c.text_secondary)
                                .child(row.url.clone()),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .type_style(&typography::SMALL)
                        .text_color(tone)
                        .child(health),
                )
        });
        let list = div()
            .id("servers")
            .role(Role::ListBox)
            .aria_label("Servers")
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .children(rows);
        let list = focus::roving(
            list,
            Axis::Vertical,
            |v: &mut Self| &mut v.server_list,
            |view, i, _, cx| {
                view.server = i;
                view.server_error = None;
                cx.notify();
            },
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(
                frame(Step::ServerPicker.screen().id, "servers", cx)
                    .empty(
                        Icon::Monitor,
                        "No servers yet",
                        "Add your team's server address below to get started.",
                    )
                    .h_auto()
                    .child(list),
            )
            .children(
                self.server_error
                    .clone()
                    .map(|e| error_state("server-error", e, theme)),
            )
            .child(
                button(
                    "continue",
                    "Continue",
                    ButtonStyle::Primary,
                    &self.continue_button,
                    theme,
                )
                .on_click(cx.listener(|view, _, window, cx| view.continue_with_server(window, cx))),
            )
            .child(
                form::field("Add a server", self.add_server.clone(), theme).child(
                    div().flex().justify_end().child(
                        button(
                            "add-server",
                            "Add server",
                            ButtonStyle::Secondary,
                            &self.add_button,
                            theme,
                        )
                        .on_click(cx.listener(|view, _, window, cx| view.add_server(window, cx))),
                    ),
                ),
            )
    }

    fn log_in_form(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        frame(Step::LogIn.screen().id, "the log-in form", cx)
            .h_auto()
            .empty(
                Icon::User,
                "No accounts on this server",
                "Be the first: create an account.",
            )
            .denied("This account is suspended. Contact the workspace owner.")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .child(form::field("Username", self.login_user.clone(), theme))
                    .child(form::field("PIN", self.login_pin.clone(), theme))
                    .children(
                        self.login_error
                            .clone()
                            .map(|e| error_state("login-error", e, theme)),
                    )
                    .child(
                        button(
                            "log-in",
                            "Log in",
                            ButtonStyle::Primary,
                            &self.login_button,
                            theme,
                        )
                        .on_click(cx.listener(|view, _, window, cx| view.log_in(window, cx))),
                    )
                    .child(form::hint(
                        "mock-hint",
                        format!("Mock server: any username logs in with PIN {MOCK_PIN}."),
                        theme,
                    )),
            )
            .child(
                div().pt(px(space::S2)).child(
                    button(
                        "to-sign-up",
                        "Create an account",
                        ButtonStyle::Ghost,
                        &self.to_signup,
                        theme,
                    )
                    .on_click(cx.listener(|view, _, window, cx| view.go(Step::SignUp, window, cx))),
                ),
            )
    }

    fn sign_up_form(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let pin = text(&self.signup_pin, cx);
        let confirm = text(&self.signup_confirm, cx);
        let mut checks: Vec<(&'static str, bool)> = rules::pin_rules(&pin)
            .iter()
            .map(|r| (r.label, r.met))
            .collect();
        checks.push(("Both PINs match", !pin.is_empty() && pin == confirm));
        frame(Step::SignUp.screen().id, "the sign-up form", cx)
            .h_auto()
            .empty(
                Icon::User,
                "Sign-ups aren't set up",
                "An admin needs to finish setting up this server first.",
            )
            .denied("This server takes new accounts by invitation only. Ask an admin for an invite link.")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .child(form::field("Username", self.signup_user.clone(), theme).child(
                        form::hint(
                            "username-hint",
                            "3 to 32 lowercase letters, digits, dots or underscores.",
                            theme,
                        ),
                    ))
                    .child(form::field("PIN", self.signup_pin.clone(), theme))
                    .child(form::field("Confirm PIN", self.signup_confirm.clone(), theme))
                    .child(form::rules("pin-rules", "PIN rules", &checks, theme))
                    .child(
                        button(
                            "sign-up",
                            "Create account",
                            ButtonStyle::Primary,
                            &self.signup_button,
                            theme,
                        )
                        .on_click(cx.listener(|view, _, window, cx| view.sign_up(window, cx))),
                    ),
            )
            .child(div().pt(px(space::S2)).child(
                button(
                    "to-log-in",
                    "I have an account",
                    ButtonStyle::Ghost,
                    &self.to_login,
                    theme,
                )
                .on_click(cx.listener(|view, _, window, cx| view.go(Step::LogIn, window, cx))),
            ))
    }

    fn locked_out(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        frame(Step::LockedOut.screen().id, "the account's status", cx)
            .h_auto()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .child(
                        div()
                            .flex()
                            .gap(px(space::S3))
                            .child(kizuna_ui_kit::icon::icon(Icon::Lock, c.warning).size(px(24.0)))
                            .child(
                                div()
                                    .flex_1()
                                    .type_style(&typography::BODY)
                                    .text_color(c.text_secondary)
                                    .child(a11y::text(
                                        "locked-why",
                                        format!(
                                            "After {} wrong PINs in a row, this account is locked for 15 minutes to keep it safe.",
                                            rules::MAX_ATTEMPTS
                                        ),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .type_style(&typography::TITLE_2)
                            .child(a11y::text(
                                "locked-countdown",
                                format!("Try again in {}", rules::countdown(self.remaining)),
                            )),
                    )
                    .child(
                        button(
                            "locked-back",
                            "Back to servers",
                            ButtonStyle::Secondary,
                            &self.locked_back,
                            theme,
                        )
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.go(Step::ServerPicker, window, cx);
                        })),
                    ),
            )
    }

    fn first_run(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let section = |id: &'static str, title: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(px(space::S3))
                .p(px(space::S4))
                .rounded(px(radius::LG))
                .border_1()
                .border_color(c.border_subtle)
                .child(
                    div()
                        .id(id)
                        .role(Role::Heading)
                        .aria_level(2)
                        .aria_label(title)
                        .type_style(&typography::TITLE_3)
                        .child(title),
                )
        };
        frame(Step::FirstRun.screen().id, "your invitations", cx)
            .h_auto()
            .denied("Only admins can create workspaces on this server. Join one with an invite instead.")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .child(
                        section("create-heading", "Create a workspace")
                            .child(form::field("Name", self.workspace_name.clone(), theme))
                            .child(
                                button(
                                    "create-workspace",
                                    "Create workspace",
                                    ButtonStyle::Primary,
                                    &self.create_button,
                                    theme,
                                )
                                .on_click(cx.listener(|view, _, window, cx| {
                                    view.create_workspace(window, cx);
                                })),
                            ),
                    )
                    .child(
                        section("join-heading", "Join with an invite")
                            .child(form::field("Invite link or code", self.invite.clone(), theme))
                            .child(
                                button(
                                    "join-workspace",
                                    "Join workspace",
                                    ButtonStyle::Secondary,
                                    &self.join_button,
                                    theme,
                                )
                                .on_click(cx.listener(|view, _, window, cx| {
                                    view.join_workspace(window, cx);
                                })),
                            ),
                    ),
            )
    }
}

impl Render for Onboarding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.server_list.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        if std::mem::take(&mut self.enter) {
            let first = self.first_control(cx);
            cx.defer_in(window, move |_, window, cx| window.focus(&first, cx));
        }
        let (title, subtitle) = match self.step {
            Step::ServerPicker => ("Choose a server", "Kizuna runs on your team's own server."),
            Step::LogIn => ("Log in", "Welcome back."),
            Step::SignUp => (
                "Create your account",
                "A username and a PIN is all it takes.",
            ),
            Step::LockedOut => ("Too many tries", "Your account is safe."),
            Step::FirstRun if self.adding => (
                "Add a workspace",
                "Make another workspace, or join one. Esc goes back.",
            ),
            Step::FirstRun => (
                "Get started",
                "Make a workspace for your team, or join one.",
            ),
        };
        let body = match self.step {
            Step::ServerPicker => self.server_picker(&theme, cx).into_any_element(),
            Step::LogIn => self.log_in_form(&theme, cx).into_any_element(),
            Step::SignUp => self.sign_up_form(&theme, cx).into_any_element(),
            Step::LockedOut => self.locked_out(&theme, cx).into_any_element(),
            Step::FirstRun => self.first_run(&theme, cx).into_any_element(),
        };
        let card = div()
            .id("onboarding-card")
            .role(Role::Main)
            .aria_label(title)
            .w_full()
            .max_w(px(440.0))
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .p(px(space::S6))
            .rounded(px(radius::XL))
            .bg(c.bg_raised)
            .border_1()
            .border_color(c.border_subtle)
            .shadow(theme.shadow(kizuna_ui_kit::Elevation::Overlay))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S1))
                    .child(
                        div()
                            .id("step-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(title)
                            .type_style(&typography::TITLE_1)
                            .child(title),
                    )
                    .child(
                        div()
                            .type_style(&typography::BODY)
                            .text_color(c.text_secondary)
                            .child(a11y::text("step-subtitle", subtitle)),
                    ),
            )
            .child(body);
        div()
            .id("onboarding")
            .key_context("Onboarding")
            .track_focus(&self.root)
            .debug_selector(|| "onboarding".into())
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(space::S6))
            .py(px(space::S10))
            .px(px(space::S4))
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .type_style(&typography::BODY)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|view, _: &Dismiss, window, cx| view.dismiss(window, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::S1))
                    .child(
                        div()
                            .type_style(&typography::DISPLAY)
                            .text_color(c.accent_text)
                            .child(a11y::text("brand", "Kizuna")),
                    )
                    .child(
                        div()
                            .type_style(&typography::BODY)
                            .text_color(c.text_secondary)
                            .child(a11y::text("tagline", "Chat that respects your time")),
                    ),
            )
            .child(card)
    }
}

/// Sets the state every screen shows (re-exported for the app's menus).
pub fn show_state(state: screen::ScreenState, cx: &mut App) {
    screen::set_state(state, cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};

    fn open(cx: &mut TestAppContext, step: Step) -> (Entity<Onboarding>, &mut VisualTestContext) {
        cx.update(kizuna_ui_kit::init);
        let (view, cx) = cx.add_window_view(move |window, cx| Onboarding::at(step, window, cx));
        cx.run_until_parked();
        (view, cx)
    }

    fn focused(cx: &mut VisualTestContext) -> String {
        cx.update(|window, cx| focus::focused_name(window, cx))
            .map_or_else(|| "nothing".into(), |n| n.to_string())
    }

    fn step(view: &Entity<Onboarding>, cx: &mut VisualTestContext) -> Step {
        view.read_with(cx, |v, _| v.step())
    }

    /// Enter / Space click on key-up, so send both halves.
    fn press(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }

    fn type_in(cx: &mut VisualTestContext, text: &str) {
        cx.simulate_input(text);
        cx.run_until_parked();
    }

    fn tab_to(cx: &mut VisualTestContext, name: &str) {
        for _ in 0..30 {
            cx.simulate_keystrokes("tab");
            cx.run_until_parked();
            if focused(cx) == name {
                return;
            }
        }
        panic!("never reached {name}");
    }

    #[gpui::test]
    fn the_whole_flow_works_by_keyboard(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, Step::ServerPicker);
        assert_eq!(focused(cx), "option:This computer", "starts on the list");
        // The unreachable server says so instead of continuing.
        cx.simulate_keystrokes("end");
        press(cx, "enter");
        assert_eq!(step(&view, cx), Step::ServerPicker);
        assert!(view.read_with(cx, |v, _| v.server_error.is_some()));
        cx.simulate_keystrokes("up");
        press(cx, "enter");
        assert_eq!(step(&view, cx), Step::LogIn);
        assert_eq!(focused(cx), "field:Username");

        // To sign up and back with Esc.
        tab_to(cx, "button:Create an account");
        press(cx, "enter");
        assert_eq!(step(&view, cx), Step::SignUp);
        assert_eq!(focused(cx), "field:Username");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(step(&view, cx), Step::ServerPicker);

        // Log in with the mock PIN: Enter in the PIN field submits.
        press(cx, "enter");
        type_in(cx, "mei.chen");
        cx.simulate_keystrokes("tab");
        type_in(cx, MOCK_PIN);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(step(&view, cx), Step::FirstRun);
        assert_eq!(focused(cx), "field:Workspace name");

        // Create a workspace: done.
        let done = std::rc::Rc::new(std::cell::RefCell::new(None));
        let seen = done.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, event: &OnboardingEvent, _| {
                *seen.borrow_mut() = Some(event.clone());
            })
            .detach();
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(done.borrow().is_none(), "a name is needed");
        type_in(cx, "Design guild");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            *done.borrow(),
            Some(OnboardingEvent::Done {
                workspace: "Design guild".into()
            })
        );
    }

    #[gpui::test]
    fn five_wrong_pins_lock_the_account_for_fifteen_minutes(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, Step::LogIn);
        type_in(cx, "mei.chen");
        for tries_left in (1..rules::MAX_ATTEMPTS).rev() {
            cx.update(|window, cx| {
                let pin = view.read(cx).login_pin.read(cx).focus_handle().clone();
                window.focus(&pin, cx);
            });
            type_in(cx, "111222");
            cx.simulate_keystrokes("enter");
            cx.run_until_parked();
            let error = view
                .read_with(cx, |v, _| v.login_error.clone())
                .expect("error");
            assert!(error.contains(&format!("{tries_left} tr")), "{error}");
        }
        cx.update(|window, cx| {
            let pin = view.read(cx).login_pin.read(cx).focus_handle().clone();
            window.focus(&pin, cx);
        });
        type_in(cx, "111222");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(step(&view, cx), Step::LockedOut);
        assert_eq!(focused(cx), "button:Back to servers");
        assert_eq!(
            view.read_with(cx, |v, _| v.remaining()),
            rules::LOCKOUT_SECS
        );
        cx.executor().advance_clock(Duration::from_secs(61));
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |v, _| v.remaining()),
            rules::LOCKOUT_SECS - 61
        );
        cx.executor()
            .advance_clock(Duration::from_secs(rules::LOCKOUT_SECS));
        cx.run_until_parked();
        assert_eq!(step(&view, cx), Step::LogIn, "unlocked: back to log in");
    }

    #[gpui::test]
    fn sign_up_ticks_the_pin_rules_and_checks_both_pins(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, Step::SignUp);
        type_in(cx, "Mei");
        cx.simulate_keystrokes("tab");
        type_in(cx, "123456");
        cx.simulate_keystrokes("tab");
        type_in(cx, "123456");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(step(&view, cx), Step::SignUp, "bad username and a sequence");
        let errors = |view: &Entity<Onboarding>, cx: &mut VisualTestContext| {
            view.read_with(cx, |v, cx| {
                [&v.signup_user, &v.signup_pin, &v.signup_confirm]
                    .map(|f| f.read(cx).error().is_some())
            })
        };
        assert_eq!(errors(&view, cx), [true, true, false]);

        // Fix them: a good PIN, then a mismatched confirmation.
        cx.update(|window, cx| {
            let v = view.read(cx);
            let fields = [
                v.signup_user.clone(),
                v.signup_pin.clone(),
                v.signup_confirm.clone(),
            ];
            for f in &fields {
                f.update(cx, |f, cx| f.update_editor(cx, |e| e.clear()));
            }
            let user = fields[0].read(cx).focus_handle().clone();
            window.focus(&user, cx);
        });
        type_in(cx, "mei.chen");
        cx.simulate_keystrokes("tab");
        type_in(cx, "402917");
        cx.simulate_keystrokes("tab");
        type_in(cx, "402918");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(errors(&view, cx), [false, false, true]);
        cx.simulate_keystrokes("backspace");
        type_in(cx, "7");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(step(&view, cx), Step::FirstRun);
    }

    #[gpui::test]
    fn added_servers_join_the_list(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, Step::ServerPicker);
        tab_to(cx, "field:Server address");
        type_in(cx, "chat");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, cx| v.add_server.read(cx).error().is_some()));
        cx.simulate_keystrokes("secondary-a backspace");
        type_in(cx, "https://kizuna.example.com");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            focused(cx),
            "option:kizuna.example.com",
            "the new server, selected"
        );
        assert_eq!(view.read_with(cx, |v, _| v.servers.len()), 4);
    }

    #[test]
    fn every_step_is_a_screen_once() {
        let mut ids: Vec<_> = Step::ALL.iter().map(|s| s.screen().id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), SCREENS.len());
    }
}
