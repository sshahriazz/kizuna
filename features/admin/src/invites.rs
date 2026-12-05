//! Invites (§6.3 "Settings: workspace"): the invite links that work now:
//! code, who made it, uses (of the most allowed) and when it expires.
//! Revoke stops one (asks first). "Create invite" opens a short form (how
//! long it lasts, how many uses) and adds the new link to the top, ready
//! to copy.
//!
//! Two sources (slice 4.2). A **sample** workspace lists the mock's
//! invites, made and revoked in memory and written to the audit log. A
//! **real** workspace ([`Invites::for_server`]) asks the server: the list
//! loads when the settings open (Retry if it can't), Create and Revoke go
//! to the server and the page changes when it answers, and a new invite
//! starts from the workspace kind's defaults.
//!
//! Keys: "Create invite" (then Expires, Max uses, Cancel, Create), "Copy
//! link" for a new one, then each invite's Revoke.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString,
    Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_session::invites::{
    EXPIRY_CHOICES, MAX_USES_CHOICES, display_code, expiry_label, max_uses_label, time_left,
};
use kizuna_session::{
    BackendError, CommandId, Invite as ServerInvite, Reply, SessionEvent, WorkspaceKind,
    invite_defaults,
};
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::badge::Tone;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card;
use kizuna_ui_kit::choice::Select;
use kizuna_ui_kit::form::copy_field;
use kizuna_ui_kit::heading;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::page_body;
use kizuna_ui_kit::menu::{ContextMenu, MenuItem, open_below};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::status::{self, Severity, inline_empty};
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::toolbar::actions;
use kizuna_ui_kit::{ActiveTheme, Theme, form};

use crate::model::Admin;
use crate::ui::{self, Ask};

/// Codes new sample invites get, in turn.
const NEW_CODES: [&str; 6] = [
    "kz-N3vH", "kz-b8Ze", "kz-T1wq", "kz-Hm4c", "kz-r9Ys", "kz-Lp6D",
];

/// An invite as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    /// As the server knows it (what Revoke sends).
    pub code: SharedString,
    /// As people read it ("8XK2-PQ7M-4D9R").
    pub shown: SharedString,
    /// Who made it: their id (the avatar's colour) and name.
    pub by_id: SharedString,
    pub by: SharedString,
    pub uses: u32,
    pub max: Option<u32>,
    /// "In 7 days", "Never".
    pub expires: SharedString,
    /// The link to share.
    pub link: SharedString,
}

impl Invite {
    /// "4 / 25", "12 / ∞".
    #[must_use]
    pub fn uses_label(&self) -> String {
        match self.max {
            Some(m) => format!("{} / {m}", self.uses),
            None => format!("{} / ∞", self.uses),
        }
    }

    /// A sample invite by mock person `by` (its link an example address,
    /// never a real one).
    fn sample(code: &str, by: &'static str, uses: u32, max: Option<u32>, expires: &str) -> Self {
        let who = mock::person_by_id(by);
        Self {
            code: code.to_owned().into(),
            shown: code.to_owned().into(),
            by_id: who.id.into(),
            by: who.name.into(),
            uses,
            max,
            expires: expires.to_owned().into(),
            link: format!("https://chat.example.org/invite/{code}").into(),
        }
    }

    /// One the server sent; `link` is its link on this server (the code
    /// when there is none).
    fn from_server(invite: &ServerInvite, link: Option<String>, now_ms: i64) -> Self {
        let shown = display_code(&invite.code);
        Self {
            code: invite.code.clone().into(),
            link: link.unwrap_or_else(|| shown.clone()).into(),
            shown: shown.into(),
            by_id: invite.created_by.clone().into(),
            by: invite.created_by_name.clone().into(),
            uses: invite.uses,
            max: invite.max_uses,
            expires: expires_in(invite.expires_at_ms, now_ms).into(),
        }
    }
}

fn sample_invites() -> Vec<Invite> {
    vec![
        Invite::sample("kz-Q4mR", "mei", 4, Some(25), "In 7 days"),
        Invite::sample("kz-W7dK", "ada", 12, None, "Never"),
        Invite::sample("kz-p2Lx", "noah", 0, Some(1), "In 23 hours"),
    ]
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// "In 7 days", "Never", "Expired" (the wording: [`time_left`]).
#[must_use]
pub fn expires_in(expires_at_ms: Option<i64>, now_ms: i64) -> String {
    match expires_at_ms {
        None => "Never".to_owned(),
        Some(at) => {
            time_left(at, now_ms).map_or_else(|| "Expired".to_owned(), |t| format!("In {t}"))
        }
    }
}

/// What a refusal says, for people.
fn why(error: &BackendError) -> String {
    match error {
        BackendError::Server(message) => message.clone(),
        BackendError::RateLimited { .. } => "Too many tries. Wait a moment, then try again.".into(),
    }
}

/// Where the invites come from.
enum Source {
    /// A sample workspace: the mock's, changed in memory (and logged).
    Sample { admin: Entity<Admin>, made: usize },
    /// A real workspace on the server.
    Server(Server),
}

struct Server {
    workspace: String,
    fetch: Fetch,
    /// The `directory.fetch_invites` waiting for its answer.
    fetching: Option<CommandId>,
    /// The `directory.create_invite` waiting for its answer.
    making: Option<CommandId>,
    /// Revokes waiting for their answer: which invite.
    revoking: HashMap<CommandId, Invite>,
    _heard: Option<Subscription>,
}

/// Where the server's list stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fetch {
    Loading,
    Ready,
    /// Nothing to show: the frame says it couldn't load, with Retry.
    Failed,
}

/// What just happened, for the person and their screen reader.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Notice {
    Done(SharedString),
    Failed(SharedString),
}

pub struct Invites {
    source: Source,
    invites: Vec<Invite>,
    /// Each invite's Revoke button.
    revoke: Vec<FocusHandle>,
    creating: bool,
    /// The form's choices: indexes into the contract's lists.
    expiry: usize,
    max_uses: usize,
    /// The invite just made, to copy.
    fresh: Option<SharedString>,
    copied: bool,
    notice: Option<Notice>,
    create: FocusHandle,
    expiry_picker: Select,
    uses_picker: Select,
    cancel: FocusHandle,
    confirm_create: FocusHandle,
    copy: FocusHandle,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    scroll: ScrollHandle,
}

impl Focusable for Invites {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.create.clone()
    }
}

fn stop(cx: &mut App) -> FocusHandle {
    cx.focus_handle().tab_stop(true)
}

impl Invites {
    /// A sample workspace's invites.
    pub fn new(admin: Entity<Admin>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        // A new sample invite lasts 7 days, with no limit.
        Self::with(
            Source::Sample { admin, made: 0 },
            sample_invites(),
            (3, 0),
            cx,
        )
    }

    /// The invites of real workspace `workspace` (its id), asked of the
    /// server now; new ones start from `kind`'s defaults.
    pub fn for_server(
        workspace: impl Into<String>,
        kind: WorkspaceKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let heard = kizuna_session::session(cx).map(|session| {
            cx.subscribe_in(&session, window, |v, _, e: &SessionEvent, window, cx| {
                v.heard(e, window, cx);
            })
        });
        let (expires_in_s, max_uses) = invite_defaults(kind);
        let at = |choices: &[u32], value: u32| choices.iter().position(|c| *c == value);
        let start = (
            at(&EXPIRY_CHOICES, expires_in_s).unwrap_or(3),
            at(&MAX_USES_CHOICES, max_uses).unwrap_or(0),
        );
        let server = Server {
            workspace: workspace.into(),
            fetch: Fetch::Loading,
            fetching: None,
            making: None,
            revoking: HashMap::new(),
            _heard: heard,
        };
        let mut view = Self::with(Source::Server(server), Vec::new(), start, cx);
        view.refetch(cx);
        view
    }

    fn with(
        source: Source,
        invites: Vec<Invite>,
        (expiry, max_uses): (usize, usize),
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            source,
            revoke: invites.iter().map(|_| stop(cx)).collect(),
            invites,
            creating: false,
            expiry,
            max_uses,
            fresh: None,
            copied: false,
            notice: None,
            create: stop(cx),
            expiry_picker: Select::new(cx),
            uses_picker: Select::new(cx),
            cancel: stop(cx),
            confirm_create: stop(cx),
            copy: stop(cx),
            menu: Slot::default(),
            dialog: Slot::default(),
            scroll: ScrollHandle::new(),
        }
    }

    /// The invites' codes, newest first.
    #[must_use]
    pub fn codes(&self) -> Vec<String> {
        self.invites.iter().map(|i| i.code.to_string()).collect()
    }

    #[must_use]
    pub fn invites(&self) -> &[Invite] {
        &self.invites
    }

    /// Still waiting for the server's list.
    #[must_use]
    pub fn loading(&self) -> bool {
        matches!(&self.source, Source::Server(s) if s.fetch == Fetch::Loading)
    }

    /// What the page last said happened ("Invite … revoked.", or why
    /// something failed).
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|n| match n {
            Notice::Done(t) | Notice::Failed(t) => t.as_ref(),
        })
    }

    /// The form's choices now: (seconds, most uses), 0 meaning never and
    /// no limit.
    #[must_use]
    pub fn choices(&self) -> (u32, u32) {
        (EXPIRY_CHOICES[self.expiry], MAX_USES_CHOICES[self.max_uses])
    }

    fn making(&self) -> bool {
        matches!(&self.source, Source::Server(s) if s.making.is_some())
    }

    /// Opens (or closes) the "Create invite" form.
    pub fn toggle_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.creating = !self.creating;
        if self.creating {
            self.fresh = None;
            window.focus(&self.expiry_picker.focus, cx);
        } else {
            window.focus(&self.create, cx);
        }
        cx.notify();
    }

    /// Makes an invite from the form (a real workspace's once the server
    /// answers).
    pub fn create_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (expires_in_s, max_uses) = self.choices();
        match &mut self.source {
            Source::Sample { admin, made } => {
                let code = NEW_CODES[*made % NEW_CODES.len()];
                *made += 1;
                let admin = admin.clone();
                let expires = match expires_in_s {
                    0 => "Never".to_owned(),
                    s => format!("In {}", expiry_label(s)),
                };
                let invite = Invite::sample(
                    code,
                    mock::ME,
                    0,
                    (max_uses > 0).then_some(max_uses),
                    &expires,
                );
                admin.update(cx, |a, cx| {
                    a.record(
                        "Created invite",
                        code,
                        vec![
                            ("Max uses", "—".to_owned(), max_uses_label(max_uses)),
                            ("Expires", "—".to_owned(), expires),
                        ],
                    );
                    cx.notify();
                });
                self.made(invite, window, cx);
            }
            Source::Server(server) => {
                if server.making.is_some() {
                    return;
                }
                let Some(session) = kizuna_session::session(cx) else {
                    self.notice = Some(Notice::Failed(
                        "Couldn't create the invite: you're not connected to a server.".into(),
                    ));
                    cx.notify();
                    return;
                };
                let workspace = server.workspace.clone();
                server.making = Some(session.update(cx, |s, cx| {
                    s.create_invite(workspace, expires_in_s, max_uses, cx)
                }));
                self.notice = None;
                cx.notify();
            }
        }
    }

    /// `invite` is made: on top, ready to copy.
    fn made(&mut self, invite: Invite, window: &mut Window, cx: &mut Context<Self>) {
        self.fresh = Some(invite.code.clone());
        self.invites.insert(0, invite);
        self.revoke.insert(0, stop(cx));
        self.copied = false;
        self.creating = false;
        self.notice = None;
        window.focus(&self.copy, cx);
        cx.notify();
    }

    fn copy_link(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = self
            .fresh
            .as_ref()
            .and_then(|code| self.invites.iter().find(|i| &i.code == code))
        else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(invite.link.to_string()));
        self.copied = true;
        cx.notify();
    }

    /// Asks, then revokes invite `ix` (a real workspace's once the server
    /// answers).
    pub fn revoke(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(invite) = self.invites.get(ix).cloned() else {
            return;
        };
        let ask = Ask::new(
            format!("Revoke invite {}?", invite.shown),
            "The link stops working at once. People who joined with it stay.",
            "Revoke invite",
        );
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, window, cx| {
                match &mut v.source {
                    Source::Sample { admin, .. } => {
                        let admin = admin.clone();
                        if let Some(gone) = v.remove(&invite.code) {
                            admin.update(cx, |a, cx| {
                                a.record(
                                    "Revoked invite",
                                    &gone.code,
                                    vec![("Uses", "—".to_owned(), gone.uses_label())],
                                );
                                cx.notify();
                            });
                        }
                    }
                    Source::Server(server) => {
                        if let Some(session) = kizuna_session::session(cx) {
                            let (workspace, code) =
                                (server.workspace.clone(), invite.code.to_string());
                            let sent =
                                session.update(cx, |s, cx| s.revoke_invite(workspace, code, cx));
                            server.revoking.insert(sent, invite.clone());
                        }
                    }
                }
                window.focus(&v.create, cx);
            },
        );
    }

    /// Takes invite `code` off the list.
    fn remove(&mut self, code: &str) -> Option<Invite> {
        let at = self.invites.iter().position(|i| i.code == code)?;
        let gone = self.invites.remove(at);
        self.revoke.remove(at);
        if self.fresh.as_ref() == Some(&gone.code) {
            self.fresh = None;
        }
        Some(gone)
    }

    /// Asks the server for the list again (Retry; a new connection).
    pub fn refetch(&mut self, cx: &mut Context<Self>) {
        let Source::Server(server) = &mut self.source else {
            return;
        };
        let Some(session) = kizuna_session::session(cx) else {
            server.fetch = Fetch::Failed;
            self.notice = Some(Notice::Failed(
                "Couldn't load invites: you're not connected to a server.".into(),
            ));
            cx.notify();
            return;
        };
        if self.invites.is_empty() {
            server.fetch = Fetch::Loading;
        }
        let workspace = server.workspace.clone();
        server.fetching = Some(session.update(cx, |s, cx| s.fetch_invites(workspace, cx)));
        cx.notify();
    }

    fn heard(&mut self, event: &SessionEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Source::Server(server) = &mut self.source else {
            return;
        };
        let (id, result) = match event {
            SessionEvent::Reply(id, result) => (*id, result),
            // A new connection (signed in again, or back online): fresh.
            SessionEvent::Welcome(_) => {
                self.refetch(cx);
                return;
            }
            _ => return,
        };
        if server.fetching == Some(id) {
            server.fetching = None;
            self.fetched(result, cx);
        } else if server.making == Some(id) {
            server.making = None;
            match result {
                Ok(Reply::Invite(made)) => {
                    let link = kizuna_session::session(cx)
                        .and_then(|s| s.read(cx).invite_link(&made.code));
                    self.made(Invite::from_server(made, link, now_ms()), window, cx);
                }
                Ok(_) => self.failed(
                    "Couldn't create the invite: the server's answer wasn't understood.".into(),
                    cx,
                ),
                Err(e) => self.failed(format!("Couldn't create the invite: {}", why(e)), cx),
            }
        } else if let Some(invite) = server.revoking.remove(&id) {
            match result {
                Ok(_) => {
                    self.remove(&invite.code);
                    self.notice = Some(Notice::Done(
                        format!("Invite {} revoked.", invite.shown).into(),
                    ));
                    cx.notify();
                }
                Err(e) => self.failed(
                    format!("Couldn't revoke invite {}: {}", invite.shown, why(e)),
                    cx,
                ),
            }
        }
    }

    fn fetched(&mut self, result: &Result<Reply, BackendError>, cx: &mut Context<Self>) {
        let list = match result {
            Ok(Reply::Invites(list)) => list,
            Ok(_) => {
                return self.failed_to_load("the server's answer wasn't understood.", cx);
            }
            Err(e) => return self.failed_to_load(&why(e), cx),
        };
        let session = kizuna_session::session(cx);
        let now = now_ms();
        self.invites = list
            .iter()
            .filter(|i| !i.revoked)
            .map(|i| {
                let link = session
                    .as_ref()
                    .and_then(|s| s.read(cx).invite_link(&i.code));
                Invite::from_server(i, link, now)
            })
            .collect();
        self.revoke = self.invites.iter().map(|_| stop(cx)).collect();
        if let Some(code) = &self.fresh
            && !self.invites.iter().any(|i| &i.code == code)
        {
            self.fresh = None;
        }
        if let Source::Server(server) = &mut self.source {
            server.fetch = Fetch::Ready;
        }
        self.notice = None;
        cx.notify();
    }

    fn failed_to_load(&mut self, why: &str, cx: &mut Context<Self>) {
        if let Source::Server(server) = &mut self.source
            && self.invites.is_empty()
        {
            server.fetch = Fetch::Failed;
        }
        self.failed(format!("Couldn't load invites: {why}"), cx);
    }

    fn failed(&mut self, message: String, cx: &mut Context<Self>) {
        self.notice = Some(Notice::Failed(message.into()));
        cx.notify();
    }

    /// The state a real workspace's list puts the frame in, when it isn't
    /// the app's own (Developer → Screen state wins).
    fn server_state(&self, cx: &App) -> Option<ScreenState> {
        let Source::Server(server) = &self.source else {
            return None;
        };
        if screen::forced(cx).is_some() {
            return None;
        }
        match server.fetch {
            Fetch::Loading => Some(ScreenState::Loading),
            Fetch::Failed => Some(ScreenState::Error),
            Fetch::Ready
                if self.invites.is_empty()
                    && !self.creating
                    && self.notice.is_none()
                    && screen::state(cx) == ScreenState::Populated =>
            {
                Some(ScreenState::Empty)
            }
            Fetch::Ready => None,
        }
    }

    fn notice_line(&self, theme: &Theme) -> Option<AnyElement> {
        Some(match self.notice.as_ref()? {
            Notice::Done(text) => {
                status::live_line("invites-notice", text.clone(), Tone::Neutral, theme)
                    .debug_selector(|| "invites-notice".into())
                    .into_any_element()
            }
            Notice::Failed(text) => {
                status::callout("invites-error", Severity::Danger, text.clone(), theme)
                    .debug_selector(|| "invites-error".into())
                    .into_any_element()
            }
        })
    }

    fn open_expiry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = EXPIRY_CHOICES
            .iter()
            .enumerate()
            .map(|(i, s)| MenuItem::new(i.to_string(), expiry_label(*s)).checked(i == self.expiry))
            .collect();
        let at = self.expiry_picker.at.get();
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            "Expires after",
            items,
            at,
            window,
            cx,
            |v, id, _, _| {
                if let Ok(i) = id.parse::<usize>() {
                    v.expiry = i.min(EXPIRY_CHOICES.len() - 1);
                }
            },
        );
    }

    fn open_uses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = MAX_USES_CHOICES
            .iter()
            .enumerate()
            .map(|(i, m)| {
                MenuItem::new(i.to_string(), max_uses_label(*m)).checked(i == self.max_uses)
            })
            .collect();
        let at = self.uses_picker.at.get();
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            "Max uses",
            items,
            at,
            window,
            cx,
            |v, id, _, _| {
                if let Ok(i) = id.parse::<usize>() {
                    v.max_uses = i.min(MAX_USES_CHOICES.len() - 1);
                }
            },
        );
    }
}

impl Render for Invites {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let open = self.menu.is_open();
        let (expires_in_s, max_uses) = self.choices();
        let making = self.making();
        let form_box = self.creating.then(|| {
            card::panel(&theme)
                .id("invite-form")
                .role(Role::Group)
                .aria_label("New invite")
                .gap(px(space::S4))
                .child(heading::section_heading(
                    "invite-form-title",
                    "New invite",
                    &theme,
                ))
                .child(
                    div()
                        .flex()
                        .gap(px(space::S4))
                        .child(form::field(
                            "Expires after",
                            self.expiry_picker.render(
                                "invite-expiry",
                                "Expires after",
                                expiry_label(expires_in_s),
                                open,
                                &theme,
                                cx.listener(|v, _, w, cx| v.open_expiry(w, cx)),
                            ),
                            &theme,
                        ))
                        .child(form::field(
                            "Max uses",
                            self.uses_picker.render(
                                "invite-uses",
                                "Max uses",
                                max_uses_label(max_uses),
                                open,
                                &theme,
                                cx.listener(|v, _, w, cx| v.open_uses(w, cx)),
                            ),
                            &theme,
                        )),
                )
                .child(
                    actions()
                        .child(
                            button(
                                "invite-cancel",
                                "Cancel",
                                ButtonStyle::Secondary,
                                &self.cancel,
                                &theme,
                            )
                            .on_click(cx.listener(|v, _, w, cx| v.toggle_form(w, cx))),
                        )
                        .child(
                            button(
                                "invite-create",
                                "Create",
                                ButtonStyle::Primary,
                                &self.confirm_create,
                                &theme,
                            )
                            .disabled(making)
                            .on_click(cx.listener(|v, _, w, cx| v.create_invite(w, cx))),
                        ),
                )
        });
        let fresh = self.fresh.clone().and_then(|code| {
            let invite = self.invites.iter().find(|i| i.code == code)?;
            let shown = invite.shown.clone();
            Some(
                card::panel(&theme)
                    .id("invite-fresh")
                    .role(Role::Status)
                    .aria_label(format!("Invite {shown} created"))
                    .child(text::strong(format!("Invite {shown} is ready"), &theme))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .child(copy_field(
                                "invite-fresh-link",
                                invite.link.clone(),
                                true,
                                &theme,
                            ))
                            .child(
                                button(
                                    "invite-copy",
                                    if self.copied { "Copied" } else { "Copy link" },
                                    ButtonStyle::Secondary,
                                    &self.copy,
                                    &theme,
                                )
                                .on_click(cx.listener(|v, _, _, cx| v.copy_link(cx))),
                            ),
                    ),
            )
        });
        let rows: Vec<_> = self
            .invites
            .iter()
            .enumerate()
            .map(|(i, inv)| {
                let revoke = self.revoke[i].clone();
                card::panel_row(i == 0, &theme)
                    .id(("invite", i))
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{}, by {}, used {}, expires: {}",
                        inv.shown,
                        inv.by,
                        inv.uses_label(),
                        inv.expires
                    ))
                    .child(
                        text::mono(inv.shown.clone(), &theme)
                            .min_w(px(96.0))
                            .flex_none(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(20.0))
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .child(
                                avatar(("invite-by", i), inv.by_id.clone(), inv.by.clone(), 20.0)
                                    .decorative(),
                            )
                            .child(text::secondary(inv.by.clone(), &theme).truncate()),
                    )
                    .child(
                        text::muted(inv.uses_label(), &theme)
                            .w(px(72.0))
                            .flex_none(),
                    )
                    .child(
                        text::muted(inv.expires.clone(), &theme)
                            .w(px(110.0))
                            .min_w_0()
                            .truncate(),
                    )
                    .child(
                        button(
                            ("invite-revoke", i),
                            "Revoke",
                            ButtonStyle::Ghost,
                            &revoke,
                            &theme,
                        )
                        .spoken(format!("Revoke {}", inv.shown))
                        .compact()
                        .fg(c.danger_text)
                        .on_click(cx.listener(move |v, _: &ClickEvent, w, cx| v.revoke(i, w, cx))),
                    )
            })
            .collect();
        let none = rows.is_empty();
        let server_state = self.server_state(cx);
        let notice = self.notice_line(&theme);
        // Failed to load: the frame has no content to say why in.
        let (notice_above, notice_in) = if server_state == Some(ScreenState::Error) {
            (notice, None)
        } else {
            (None, notice)
        };
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(space::S4))
                    .child(div().flex_1().min_w_0().child(heading::page_title(
                        "invites",
                        "Invites",
                        Some("Links that let people join the workspace. Revoke one to stop it working.".into()),
                        &theme,
                    )))
                    .child(
                        button(
                            "create-invite",
                            "Create invite",
                            if self.creating {
                                ButtonStyle::Secondary
                            } else {
                                ButtonStyle::Primary
                            },
                            &self.create,
                            &theme,
                        )
                        .aria_expanded(self.creating)
                        .on_click(cx.listener(|v, _, w, cx| v.toggle_form(w, cx))),
                    ),
            )
            .children(notice_in)
            .children(form_box)
            .children(fresh)
            .child(
                card::table(&theme)
                    .id("invite-list")
                    .role(Role::List)
                    .aria_label(format!("Active invites, {}", self.invites.len()))
                    .children(rows)
                    .when(none, |d| {
                        d.child(inline_empty(
                            "No active invites. Create one to bring people in.",
                            &theme,
                        ))
                    }),
            );
        let frame = screen::frame("admin.invites", "invites", cx)
            .empty(
                Icon::Users,
                "No invites",
                "Create an invite to bring people in.",
            )
            .denied("Managing invites needs the Manage invites permission. Ask a workspace admin.");
        let this = cx.entity().downgrade();
        let frame = match server_state {
            Some(ScreenState::Error) => frame.state(ScreenState::Error).on_retry(move |_, cx| {
                let _ = this.update(cx, |v, cx| v.refetch(cx));
            }),
            Some(ScreenState::Empty) => frame.state(ScreenState::Empty).empty_action(
                button(
                    "create-first-invite",
                    "Create invite",
                    ButtonStyle::Primary,
                    &self.create,
                    &theme,
                )
                .on_click(cx.listener(|v, _, w, cx| v.toggle_form(w, cx))),
            ),
            Some(state) => frame.state(state),
            None => frame,
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(notice_above.map(|n| div().p(px(space::S4)).child(n)))
            .child(frame.child(page_body("invites-scroll", &self.scroll, content)))
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
