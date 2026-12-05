//! Onboarding (slices 1.10, 3.1, 3.2): the screens before the shell.
//!
//! 1. **Server picker:** the app's name, the servers it knows (with whether
//!    each answers), and a field to add one.
//! 2. **Sign in** ([`sign_in`]): "Sign in" opens the server's identity
//!    server (ADR 027) in the system browser, where people use their
//!    passkey or password; "Create an account" opens its sign-up page (open
//!    sign-up). Kizuna never sees a password. While the browser is out the
//!    screen waits (open it again, copy the link, cancel); it can come back
//!    cancelled or failed, with what to do next.
//! 3. **Choose your username** ([`username`]): once, right after a new
//!    account's first sign-in; then it's fixed.
//! 4. **Join by invite** ([`join`]): an invite link or code, a preview of
//!    the workspace, then (signed out) sign in or create an account (the
//!    same browser flow), and the workspace opens.
//! 5. **First run:** create a workspace or join one with an invite.
//!
//! All keyboard: Tab between controls, Enter submits, Esc goes back a step
//! (or cancels a sign-in that is waiting). Screen readers hear every change
//! of state (a live region, like the status bar's connection news).
//!
//! Live (the app has a server, [`kizuna_session::Session::is_live`]): the
//! picker shows that server, signing in opens the real browser flow and the
//! session is kept in the keychain, the username is kept by the server,
//! invites are looked up and accepted there, and workspaces are created
//! there. Otherwise it's the simulation: no browser opens and no account
//! exists anywhere. What the browser "does" is picked under Developer →
//! Sign-in outcome ([`set_sign_in_outcome`]); the join screen's hint lists
//! the simulated invite codes. Fake auth never touches real data.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, div, prelude::*, px,
};
use kizuna_client_core::mock::{self, Health};
use kizuna_ui_kit::badge::{self, Tone};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{Density, list_item};
use kizuna_ui_kit::screen::{self, Place, ScreenInfo, frame};
use kizuna_ui_kit::status::error_state;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{
    ActiveTheme, Dismiss, FocusNext, FocusPrev, TextEditor, TextEditorEvent, Theme, TypographyExt,
    a11y, card, form, heading, link, text, toolbar, typography,
};

mod create;
pub mod join;
mod live;
mod mock_invites;
pub mod sign_in;
pub mod username;

pub use create::{ADMINS_ONLY, CHECKING, CreateAccess};
pub use join::JoinPhase;
pub use sign_in::{
    BrowserFlow, Failure, SignInOutcome, SignInPhase, set_sign_in_outcome, sign_in_outcome,
};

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
        id: "onboarding.sign-in",
        name: "Sign in",
        area: "Onboarding",
        place: Place::Window,
        covers: &[
            "Sign in",
            "Sign in › opens the identity server in the system browser; waiting",
            "Sign in › create an account (open sign-up, in the browser)",
            "Sign in › cancelled and failed states",
        ],
        path: "Server picker → Continue (Developer → Sign-in outcome picks what the browser does)",
    },
    ScreenInfo {
        id: "onboarding.username",
        name: "Choose your username",
        area: "Onboarding",
        place: Place::Window,
        covers: &["Sign in › choose your username (once, after the first sign-in)"],
        path: "Sign in → Create an account (the browser comes back with a new account)",
    },
    ScreenInfo {
        id: "onboarding.join",
        name: "Join by invite",
        area: "Onboarding",
        place: Place::Window,
        covers: &[
            "Join by invite",
            "Join by invite › accept",
            "Join by invite › sign in or create an account; then join",
        ],
        path: "Sign in → Join with an invite (on a server: the link or code someone sent; the simulation: try invite 8XK2-PQ7M)",
    },
    ScreenInfo {
        id: "onboarding.first-run",
        name: "Create or join a workspace",
        area: "Onboarding",
        place: Place::Window,
        covers: &["First-run \"create or join workspace\""],
        path: "Sign in → Sign in (the browser comes back signed in)",
    },
];

/// Where onboarding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    ServerPicker,
    SignIn,
    /// Right after a new account's first sign-in.
    Username,
    Join,
    FirstRun,
}

impl Step {
    pub const ALL: [Self; 5] = [
        Self::ServerPicker,
        Self::SignIn,
        Self::Username,
        Self::Join,
        Self::FirstRun,
    ];

    /// This step's entry in [`SCREENS`].
    #[must_use]
    pub fn screen(self) -> &'static ScreenInfo {
        let id = match self {
            Self::ServerPicker => "onboarding.server-picker",
            Self::SignIn => "onboarding.sign-in",
            Self::Username => "onboarding.username",
            Self::Join => "onboarding.join",
            Self::FirstRun => "onboarding.first-run",
        };
        SCREENS
            .iter()
            .find(|s| s.id == id)
            .expect("every step is a screen")
    }
}

/// What onboarding tells the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnboardingEvent {
    /// Finished: open the shell (with this workspace; `id`: a workspace
    /// on the server, else one of the simulation's).
    Done {
        workspace: SharedString,
        id: Option<SharedString>,
    },
    /// Esc while adding a workspace from the shell: back to it.
    Cancel,
}

/// A server in the picker.
#[derive(Debug, Clone)]
struct ServerRow {
    name: SharedString,
    url: SharedString,
    /// Where its people sign in (its identity server's host).
    identity: SharedString,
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

/// What screen readers were last told (a live region says it).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Announcement {
    text: SharedString,
    /// Interrupts (failures) rather than waiting for a pause.
    urgent: bool,
    /// Counts announcements, so the same words can be said again.
    serial: u32,
}

/// How long the "Copied" on a copy button lasts.
const COPIED_FOR: Duration = Duration::from_secs(2);

pub struct Onboarding {
    step: Step,
    /// The app's server and session, when it has one (else the mock).
    live: Option<(Entity<kizuna_session::Session>, String)>,
    /// Live server checks (health, where it signs in).
    _checks: Vec<Task<()>>,
    /// Opened from the shell's rail to add a workspace (Esc cancels).
    adding: bool,
    /// Focus the step's first control once it is drawn.
    enter: bool,
    root: FocusHandle,
    announcement: Option<Announcement>,
    /// Which copy button says "Copied" (its id), for a moment.
    copied: Option<&'static str>,
    _revert: Option<Task<()>>,
    // server picker
    servers: Vec<ServerRow>,
    server_list: RovingList,
    server: usize,
    server_error: Option<SharedString>,
    add_server: Entity<TextEditor>,
    add_button: FocusHandle,
    continue_button: FocusHandle,
    picker_join: FocusHandle,
    // sign in
    sign_in: SignInPhase,
    /// What the browser is opened for.
    flow: BrowserFlow,
    /// Signing in to join this invite's workspace (from "Accept invite").
    pending_invite: Option<join::Card>,
    sign_in_button: FocusHandle,
    create_account: FocusHandle,
    sign_in_join: FocusHandle,
    open_again: FocusHandle,
    copy_sign_in: FocusHandle,
    cancel_sign_in: FocusHandle,
    try_again: FocusHandle,
    copy_details: FocusHandle,
    /// The browser's answer, on its way (dropped: never comes).
    _waiting: Option<Task<()>>,
    /// Live: stops the wait for the browser (set on cancel).
    cancel: Option<Arc<AtomicBool>>,
    /// Live: the sign-in link, once the server said where.
    link: Option<String>,
    /// What went wrong, for "Copy details" (live).
    failure_detail: Option<String>,
    /// Why the person is signing in again (the server ended their session).
    notice: Option<SharedString>,
    // username
    username: Entity<TextEditor>,
    confirm_username: FocusHandle,
    /// Waiting for the server to keep the username.
    saving_username: bool,
    _saving: Option<Task<()>>,
    /// The invite to join once the username is chosen.
    then_join: Option<join::Card>,
    // join by invite
    join: JoinPhase,
    /// The invite being looked at or accepted.
    joining: Option<join::Card>,
    /// Live: the server is looking up this code (canonical).
    looking_up: Option<(String, Task<()>)>,
    /// Live: joining, waiting for the server's answer.
    accepting: Option<kizuna_session::CommandId>,
    /// Live: why joining failed (shown under the invite).
    join_error: Option<SharedString>,
    /// Where Esc and "Not now" go back to.
    join_from: Step,
    invite_code: Entity<TextEditor>,
    look_up: FocusHandle,
    accept: FocusHandle,
    not_now: FocusHandle,
    join_sign_in: FocusHandle,
    join_create: FocusHandle,
    join_sign_in_now: FocusHandle,
    // first run
    workspace_name: Entity<TextEditor>,
    kind: kizuna_client_core::backend::WorkspaceKind,
    kind_list: RovingList,
    /// The create waiting for the server.
    creating: Option<kizuna_session::CommandId>,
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

/// A link on its own line, named for tests (`"link:<label>"`).
fn link_row(
    id: &'static str,
    lead: Option<&'static str>,
    label: &'static str,
    handle: &FocusHandle,
    theme: &Theme,
    cx: &mut Context<Onboarding>,
    go: impl Fn(&mut Onboarding, &mut Window, &mut Context<Onboarding>) + 'static,
) -> gpui::Div {
    focus::name(handle, format!("link:{label}"), cx);
    div()
        .pt(px(space::S2))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(space::S1))
        .children(lead.map(|lead| text::secondary(lead, theme)))
        .child(
            link::link(id, label)
                .focusable(handle)
                .child(label)
                .on_click(cx.listener(move |view, _, window, cx| go(view, window, cx))),
        )
}

impl Onboarding {
    /// Onboarding at its first step.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::at(Step::ServerPicker, window, cx)
    }

    /// Onboarding at `step` (the screen list and snapshots open each one).
    pub fn at(step: Step, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let live = live::session(cx);
        let servers: Vec<ServerRow> = match &live {
            // Live: the server this build connects to; checked below.
            Some((_, base)) => vec![ServerRow {
                name: host_of_url(base).into(),
                url: base.clone().into(),
                identity: SharedString::default(),
                health: None,
            }],
            None => mock::SERVERS
                .iter()
                .map(|s| ServerRow {
                    name: s.name.into(),
                    url: s.url.into(),
                    identity: s.identity.into(),
                    health: Some(s.health),
                })
                .collect(),
        };
        let mut server_list =
            RovingList::new(servers.iter().map(|s| s.name.clone()).collect(), false, cx);
        let server = 0;
        server_list.select(server);
        let add_server = field(cx, |cx| {
            TextEditor::single_line("Server address", cx).placeholder("https://chat.example.org")
        });
        // An example link in the shape this server's codes have.
        let example_link = if live.is_some() {
            "https://chat.example.org/invite/8XK2-PQ7M-4D9R"
        } else {
            "https://chat.example.org/invite/8XK2-PQ7M"
        };
        let invite_code = field(cx, |cx| {
            TextEditor::single_line("Invite link or code", cx).placeholder(example_link)
        });
        let workspace_name = field(cx, |cx| {
            TextEditor::single_line("Workspace name", cx).placeholder("e.g. Design guild")
        });
        let invite = field(cx, |cx| {
            TextEditor::single_line("Invite link or code", cx).placeholder(example_link)
        });
        let username = field(cx, |cx| TextEditor::single_line("Username", cx));

        let mut subscriptions = Vec::new();
        let mut on_submit =
            |field: &Entity<TextEditor>, f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                subscriptions.push(cx.subscribe_in(
                    field,
                    window,
                    move |view, _, event: &TextEditorEvent, window, cx| match event {
                        TextEditorEvent::Submit => f(view, window, cx),
                        TextEditorEvent::Changed => cx.notify(),
                    },
                ));
            };
        on_submit(&add_server, Self::add_server);
        on_submit(&workspace_name, Self::create_workspace);
        on_submit(&invite, Self::join_workspace);
        // The username is checked as it is typed.
        subscriptions.push(cx.subscribe_in(
            &username,
            window,
            |view, _, event: &TextEditorEvent, window, cx| match event {
                TextEditorEvent::Submit => view.confirm_username(window, cx),
                TextEditorEvent::Changed => view.check_username_as_typed(cx),
            },
        ));
        // The invite code is checked as it is typed.
        subscriptions.push(cx.subscribe_in(
            &invite_code,
            window,
            |view, _, event: &TextEditorEvent, window, cx| match event {
                TextEditorEvent::Submit => view.look_up_invite(window, cx),
                TextEditorEvent::Changed => view.check_invite_as_typed(cx),
            },
        ));
        subscriptions.push(kizuna_ui_kit::theme::follow_system_appearance(window, cx));
        subscriptions.push(a11y::follow(window, cx));
        // Live: the server's answers to creating a workspace.
        if let Some((session, _)) = &live {
            subscriptions.push(create::follow(session, window, cx));
        }

        let mut view = Self {
            step,
            live,
            _checks: Vec::new(),
            adding: false,
            enter: true,
            root: cx.focus_handle(),
            announcement: None,
            copied: None,
            _revert: None,
            servers,
            server_list,
            server,
            server_error: None,
            add_server,
            add_button: stop(cx),
            continue_button: stop(cx),
            picker_join: stop(cx),
            sign_in: SignInPhase::Ready,
            flow: BrowserFlow::SignIn,
            pending_invite: None,
            sign_in_button: stop(cx),
            create_account: stop(cx),
            sign_in_join: stop(cx),
            open_again: stop(cx),
            copy_sign_in: stop(cx),
            cancel_sign_in: stop(cx),
            try_again: stop(cx),
            copy_details: stop(cx),
            _waiting: None,
            cancel: None,
            link: None,
            failure_detail: None,
            notice: None,
            username,
            confirm_username: stop(cx),
            saving_username: false,
            _saving: None,
            then_join: None,
            join: JoinPhase::Enter,
            joining: None,
            looking_up: None,
            accepting: None,
            join_error: None,
            join_from: Step::SignIn,
            invite_code,
            look_up: stop(cx),
            accept: stop(cx),
            not_now: stop(cx),
            join_sign_in: stop(cx),
            join_create: stop(cx),
            join_sign_in_now: stop(cx),
            workspace_name,
            kind: kizuna_client_core::backend::WorkspaceKind::Team,
            kind_list: create::kind_list(cx),
            creating: None,
            create_button: stop(cx),
            invite,
            join_button: stop(cx),
            _subscriptions: subscriptions,
        };
        if view.live.is_some() {
            view.check_server(0, cx);
        }
        view.propose_mock_username(cx);
        view
    }

    /// Mock: the username step opened directly (the screen list) starts at
    /// the mock proposal, as it would after signing up.
    fn propose_mock_username(&mut self, cx: &mut Context<Self>) {
        if self.step == Step::Username && self.live.is_none() {
            self.propose_username(mock_invites::PROPOSED_USERNAME, cx);
        }
    }

    /// Live: whether server `i` answers, and where its people sign in.
    fn check_server(&mut self, i: usize, cx: &mut Context<Self>) {
        let base = self.servers[i].url.to_string();
        self._checks.push(cx.spawn(async move |this, cx| {
            let (rtt, identity) = cx
                .background_executor()
                .spawn(async move { (live::round_trip_ms(&base), live::identity_host(&base)) })
                .await;
            this.update(cx, |view, cx| {
                if let Some(row) = view.servers.get_mut(i) {
                    row.health = Some(
                        rtt.map_or(Health::Unreachable, |rtt_ms| Health::Reachable { rtt_ms }),
                    );
                    if let Some(identity) = identity {
                        row.identity = identity.into();
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Where the current server's people sign in, as people read it.
    fn identity_name(&self) -> String {
        match self.current_server().identity.as_ref() {
            "" => "your server's sign-in page".to_owned(),
            host => host.to_owned(),
        }
    }

    /// The current server signs in at `identity` (live: learned on the way).
    fn set_identity(&mut self, identity: SharedString) {
        let server = self.server;
        if let Some(row) = self.servers.get_mut(server) {
            row.identity = identity;
        }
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

    /// What screen readers were last told, if anything.
    #[must_use]
    pub fn announcement(&self) -> Option<SharedString> {
        self.announcement.as_ref().map(|a| a.text.clone())
    }

    /// Goes to `step` and focuses its first control once drawn.
    pub fn go(&mut self, step: Step, _: &mut Window, cx: &mut Context<Self>) {
        self.set_step(step, cx);
    }

    /// Goes to `step` (from a task, without a window): each step starts
    /// afresh.
    fn set_step(&mut self, step: Step, cx: &mut Context<Self>) {
        if step == Step::Join && self.step != Step::Join {
            self.join_from = match self.step {
                Step::ServerPicker => Step::ServerPicker,
                // Live: the first run's invite field opens the join screen.
                Step::FirstRun => Step::FirstRun,
                _ => Step::SignIn,
            };
            self.reset_join(cx);
        }
        self.stop_waiting();
        if step != Step::Username {
            self.then_join = None;
            self.saving_username = false;
            self._saving = None;
        }
        self.step = step;
        self.enter = true;
        self.server_error = None;
        self.sign_in = SignInPhase::Ready;
        self.flow = BrowserFlow::SignIn;
        self.pending_invite = None;
        self.link = None;
        self.failure_detail = None;
        self.notice = None;
        self.copied = None;
        self.propose_mock_username(cx);
        cx.notify();
    }

    /// The server ended the session (`why`, in plain words): shown on the
    /// sign-in screen and said at once.
    pub fn session_ended(&mut self, why: impl Into<SharedString>, cx: &mut Context<Self>) {
        let why = why.into();
        self.announce(why.clone(), true);
        self.notice = Some(why);
        cx.notify();
    }

    /// Why signing in again, if the server ended the session.
    #[must_use]
    pub fn notice(&self) -> Option<SharedString> {
        self.notice.clone()
    }

    /// Says `text` to screen readers (`urgent`: at once).
    fn announce(&mut self, text: impl Into<SharedString>, urgent: bool) {
        let serial = self.announcement.as_ref().map_or(1, |a| a.serial + 1);
        self.announcement = Some(Announcement {
            text: text.into(),
            urgent,
            serial,
        });
    }

    /// Puts `value` on the clipboard; button `which` says "Copied" for a
    /// moment.
    fn copy(&mut self, which: &'static str, value: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(value));
        self.copied = Some(which);
        self._revert = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            this.update(cx, |v, cx| {
                v.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// A copy button's label: `label`, or "Copied" just after.
    fn copy_label(&self, which: &'static str, label: &'static str) -> &'static str {
        if self.copied == Some(which) {
            "Copied"
        } else {
            label
        }
    }

    fn current_server(&self) -> &ServerRow {
        &self.servers[self.server]
    }

    fn first_control(&self, cx: &App) -> FocusHandle {
        match self.step {
            Step::ServerPicker => self.server_list.handle(self.server_list.active()),
            Step::SignIn => self.sign_in_first_control(),
            Step::Username => self.username.read(cx).focus_handle().clone(),
            Step::Join => self.join_first_control(cx),
            // The name when the form shows; else the invite.
            Step::FirstRun if self.create_access(cx) == create::CreateAccess::Allowed => {
                self.workspace_name.read(cx).focus_handle().clone()
            }
            Step::FirstRun => self.invite.read(cx).focus_handle().clone(),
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
            url: url.clone().into(),
            identity: if self.live.is_some() {
                SharedString::default()
            } else {
                format!("idm.{host}").into()
            },
            health: None,
        });
        if self.live.is_some() {
            self.check_server(self.servers.len() - 1, cx);
        }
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

    /// Whether the chosen server answers; says why not if it doesn't.
    fn server_ok(&mut self, cx: &mut Context<Self>) -> bool {
        let row = &self.servers[self.server];
        if let Some((_, base)) = &self.live
            && row.url.as_ref() != base.as_str()
        {
            self.server_error = Some(
                format!(
                    "This version of Kizuna connects to {base} only, for now. Pick it to continue."
                )
                .into(),
            );
            cx.notify();
            return false;
        }
        if row.health == Some(Health::Unreachable) {
            self.server_error = Some(
                format!(
                    "Can't reach {}. Pick another server, or check the address.",
                    row.url
                )
                .into(),
            );
            cx.notify();
            return false;
        }
        true
    }

    fn continue_with_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.server_ok(cx) {
            self.go(Step::SignIn, window, cx);
        }
    }

    fn join_from_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.server_ok(cx) {
            self.go(Step::Join, window, cx);
        }
    }

    // ── first run ───────────────────────────────────────────────────────

    /// The first run's "Join workspace". Live: the invite is looked up on
    /// the join screen (a preview, then Accept). The simulation: any
    /// well-formed link or code opens a made-up workspace.
    fn join_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let invite = text(&self.invite, cx);
        if self.live.is_some() {
            match join::parse_live(&invite) {
                join::Parsed::Code(code) => {
                    set_error(&self.invite, None, cx);
                    self.set_step(Step::Join, cx);
                    let shown = kizuna_session::invites::display_code(&code);
                    self.invite_code.update(cx, |f, cx| {
                        f.update_editor(cx, |e| {
                            e.clear();
                            e.insert_text(&shown);
                        });
                    });
                    self.look_up_invite(window, cx);
                }
                join::Parsed::Incomplete(why) | join::Parsed::Wrong(why) => {
                    set_error(&self.invite, Some(why), cx);
                    self.announce(why, true);
                    cx.notify();
                }
            }
            return;
        }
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
                id: None,
            });
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.adding {
            cx.emit(OnboardingEvent::Cancel);
            return;
        }
        match self.step {
            Step::ServerPicker => cx.propagate(),
            Step::SignIn if self.sign_in == SignInPhase::Waiting => {
                self.cancel_sign_in(cx);
            }
            Step::SignIn => match self.pending_invite.clone() {
                Some(invite) => self.back_to_invite(invite, cx),
                None => self.go(Step::ServerPicker, window, cx),
            },
            // Signed in already: the username is chosen before going on.
            Step::Username => {}
            Step::Join => self.join_back(window, cx),
            Step::FirstRun => self.go(Step::SignIn, window, cx),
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
                Some(Health::Reachable { .. }) => Tone::Good,
                Some(Health::Unreachable) => Tone::Danger,
                None => Tone::Neutral,
            };
            list_item(
                ("server", i),
                Role::ListBoxOption,
                format!("{}, {}, {health}", row.name, row.url),
            )
            .density(Density::Tall)
            .focusable(&self.server_list.handle(i))
            .selected(selected)
            .aria_position_in_set(i + 1)
            .aria_size_of_set(self.servers.len())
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
            .child(text::two_lines(row.name.clone(), row.url.clone(), theme))
            .child(badge::status(health, tone, theme))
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
                    toolbar::actions().child(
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
            .child(link_row(
                "picker-join",
                Some("Have an invite?"),
                "Join with an invite",
                &self.picker_join,
                theme,
                cx,
                Self::join_from_picker,
            ))
    }

    fn first_run(&mut self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Under the card's level-1 title, each section's heading is level 2.
        let section = |id: &'static str, title: &'static str| {
            card::panel(theme).child(heading::section_heading(id, title, theme).aria_level(2))
        };
        frame(Step::FirstRun.screen().id, "your invitations", cx)
            .h_auto()
            .denied(create::ADMINS_ONLY)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .child(
                        section("create-heading", "Create a workspace")
                            .children(self.create_form(theme, cx)),
                    )
                    .child(
                        section("join-heading", "Join with an invite")
                            .child(form::field(
                                "Invite link or code",
                                self.invite.clone(),
                                theme,
                            ))
                            .child(
                                button(
                                    "join-workspace",
                                    "Join workspace",
                                    ButtonStyle::Secondary,
                                    &self.join_button,
                                    theme,
                                )
                                .on_click(cx.listener(
                                    |view, _, window, cx| {
                                        view.join_workspace(window, cx);
                                    },
                                )),
                            ),
                    ),
            )
    }

    /// The card's title and the line under it.
    fn titles(&self) -> (SharedString, SharedString) {
        let (title, subtitle): (&str, String) = match self.step {
            Step::ServerPicker => (
                "Choose a server",
                "Kizuna runs on your team's own server.".into(),
            ),
            Step::SignIn => return self.sign_in_titles(),
            Step::Username => (
                "Choose your username",
                "It's how people find and mention you.".into(),
            ),
            Step::Join => return self.join_titles(),
            Step::FirstRun if self.adding => (
                "Add a workspace",
                "Make another workspace, or join one. Esc goes back.".into(),
            ),
            Step::FirstRun => (
                "Get started",
                "Make a workspace for your team, or join one.".into(),
            ),
        };
        (title.to_owned().into(), subtitle.into())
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
        let (title, subtitle) = self.titles();
        let body = match self.step {
            Step::ServerPicker => self.server_picker(&theme, cx).into_any_element(),
            Step::SignIn => self.sign_in_screen(&theme, cx).into_any_element(),
            Step::Username => self.username_screen(&theme, cx).into_any_element(),
            Step::Join => self.join_screen(&theme, cx).into_any_element(),
            Step::FirstRun => self.first_run(&theme, cx).into_any_element(),
        };
        // The same words again get a no-break space, so they are said again.
        let announcement = self.announcement.as_ref().map(|a| {
            let text = if a.serial.is_multiple_of(2) {
                format!("{}\u{a0}", a.text)
            } else {
                a.text.to_string()
            };
            a11y::live_region("announcement", text, a.urgent)
        });
        let card = card::floating(&theme)
            .id("onboarding-card")
            .role(Role::Main)
            .aria_label(title.clone())
            .w_full()
            .max_w(px(440.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .p(px(space::S6))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(heading::title(
                                "step-title",
                                title,
                                1,
                                &typography::TITLE_1,
                                &theme,
                            ))
                            .child(text::readable(
                                "step-subtitle",
                                subtitle,
                                text::secondary,
                                &theme,
                            )),
                    )
                    .child(body),
            );
        div()
            .id("onboarding")
            .key_context("Onboarding")
            .track_focus(&self.root)
            .debug_selector(|| "onboarding".into())
            .relative()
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
            .children(announcement)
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
                    .child(text::readable(
                        "tagline",
                        "Chat that respects your time",
                        text::secondary,
                        &theme,
                    )),
            )
            .child(card)
    }
}

impl Drop for Onboarding {
    fn drop(&mut self) {
        // A live sign-in still waiting for the browser stops listening.
        self.stop_waiting();
    }
}

/// `https://chat.example.org:8443/x` → `chat.example.org`.
fn host_of_url(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', ':']).next().unwrap_or(rest).to_owned()
}

/// Sets the state every screen shows (re-exported for the app's menus).
pub fn show_state(state: screen::ScreenState, cx: &mut App) {
    screen::set_state(state, cx);
}

#[cfg(test)]
mod tests;
