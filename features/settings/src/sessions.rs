//! Settings → Sessions and devices (slice 3.3): where you're signed in.
//! This device comes first (marked "This device"); any other can be
//! revoked, after a confirmation, and then it's signed out at once.
//! **Sign out of all other sessions** revokes every one but this device.
//!
//! The list comes from the backend (`identity.fetch_sessions`; the mock's
//! own sessions without a server) and stays current: a sign-in or a revoke
//! on another device arrives as a push. Revoking takes the row off at once
//! and sends `identity.revoke_session`; if the server refuses, the list is
//! fetched again and the notice says why.
//!
//! Keys: the list is one tab stop (↑ ↓ Home End; Enter revokes the
//! session, after the question); Tab reaches the active row's **Revoke**,
//! then **Sign out of all other sessions**.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    App, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render,
    Role, SharedString, Styled, Subscription, Window, div, prelude::*,
};
use kizuna_client_core::backend::{
    BackendError, Command, CommandId, DeviceSession, Push, Reply, RevokeTarget,
};
use kizuna_session::{Session, SessionEvent};
use kizuna_ui_kit::badge::{self, Tone};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{Density, list_item};
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Shape, Slot};
use kizuna_ui_kit::screen::ScreenState;
use kizuna_ui_kit::{ActiveTheme, card, heading, media, screen, status, text};

use crate::common::{self, stop};

/// One session as the screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    /// "MacBook Pro".
    pub device: String,
    /// "Kizuna 0.4.2 for macOS".
    pub app: String,
    /// "Lagos, Nigeria"; empty when unknown.
    pub place: String,
    /// "Active now", "2 hours ago".
    pub active: String,
    /// The device you are using now (it can't be revoked from here).
    pub this_device: bool,
}

impl Row {
    fn new(s: &DeviceSession, now_ms: i64) -> Self {
        Self {
            id: s.id.clone(),
            device: s.device_name.clone(),
            app: format!("Kizuna {} for {}", s.app_version, s.platform.label()),
            place: s.place.clone(),
            active: active(s.last_seen_at_ms, now_ms, s.is_current),
            this_device: s.is_current,
        }
    }

    /// "MacBook Pro (Kizuna 0.4.2 for macOS, Lagos, Nigeria)".
    fn described(&self) -> String {
        if self.place.is_empty() {
            format!("{} ({})", self.device, self.app)
        } else {
            format!("{} ({}, {})", self.device, self.app, self.place)
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// When a session was last used, in words.
#[must_use]
pub fn active(last_seen_ms: i64, now_ms: i64, this_device: bool) -> String {
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    let ago = now_ms.saturating_sub(last_seen_ms).max(0);
    let plural = |n: i64, unit: &str| {
        if n == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{n} {unit}s ago")
        }
    };
    match ago {
        _ if this_device => "Active now".to_owned(),
        a if a < 5 * MINUTE => "Active now".to_owned(),
        a if a < HOUR => plural(a / MINUTE, "minute"),
        a if a < DAY => plural(a / HOUR, "hour"),
        a if a < 2 * DAY => "Yesterday".to_owned(),
        a if a < 14 * DAY => plural(a / DAY, "day"),
        a => plural(a / (7 * DAY), "week"),
    }
}

fn label(s: &Row) -> String {
    let mut out = format!("{}, {}", s.device, s.app);
    for part in [&s.place, &s.active] {
        if !part.is_empty() {
            out.push_str(", ");
            out.push_str(part);
        }
    }
    if s.this_device {
        out.push_str(", this device");
    }
    out
}

/// Where the list stands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Fetch {
    Loading,
    Ready,
    /// Nothing to show: the frame says it couldn't load, with Retry.
    Failed,
}

pub struct SessionSettings {
    sessions: Vec<Row>,
    fetch: Fetch,
    /// The `identity.fetch_sessions` waiting for its answer.
    fetching: Option<CommandId>,
    /// Revokes waiting for their answer: who they sign out.
    revoking: HashMap<CommandId, Vec<String>>,
    list: RovingList,
    revoke_buttons: Vec<FocusHandle>,
    sign_out_all: FocusHandle,
    dialog: Slot<Dialog>,
    notice: Option<SharedString>,
    _heard: Option<Subscription>,
}

impl SessionSettings {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let session = kizuna_session::session(cx);
        let heard = session
            .as_ref()
            .map(|session| cx.subscribe(session, |v, _, e: &SessionEvent, cx| v.heard(e, cx)));
        let mut view = Self {
            sessions: Vec::new(),
            fetch: Fetch::Loading,
            fetching: None,
            revoking: HashMap::new(),
            list: RovingList::new(Vec::new(), false, cx),
            revoke_buttons: Vec::new(),
            sign_out_all: stop(cx),
            dialog: Slot::default(),
            notice: None,
            _heard: heard,
        };
        match session {
            Some(session) => view.fetch(&session, cx),
            // No app session (a view on its own): the mock's sessions, here.
            None => view.show(&kizuna_client_core::mock::device_sessions(now_ms()), cx),
        }
        view
    }

    /// The sessions shown, this device first.
    #[must_use]
    pub fn sessions(&self) -> &[Row] {
        &self.sessions
    }

    /// Still waiting for the list.
    #[must_use]
    pub fn loading(&self) -> bool {
        self.fetch == Fetch::Loading
    }

    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    fn fetch(&mut self, session: &Entity<Session>, cx: &mut Context<Self>) {
        if self.sessions.is_empty() {
            self.fetch = Fetch::Loading;
        }
        self.fetching = Some(session.update(cx, |s, cx| s.send(Command::FetchSessions, cx)));
        cx.notify();
    }

    /// Asks for the list again (Retry).
    pub fn refetch(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = kizuna_session::session(cx) {
            self.fetch(&session, cx);
        }
    }

    fn show(&mut self, list: &[DeviceSession], cx: &mut Context<Self>) {
        let now = now_ms();
        let mut rows: Vec<Row> = list.iter().map(|s| Row::new(s, now)).collect();
        rows.sort_by_key(|r| !r.this_device); // stable: the rest keep the server's order
        self.sessions = rows;
        self.fetch = Fetch::Ready;
        self.rebuild(cx);
        cx.notify();
    }

    fn heard(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        match event {
            SessionEvent::Reply(id, result) if self.fetching == Some(*id) => {
                self.fetching = None;
                match result {
                    Ok(Reply::Sessions(list)) => self.show(list, cx),
                    Ok(_) => self.failed_to_load("The server's answer wasn't understood.", cx),
                    Err(e) => self.failed_to_load(e.message(), cx),
                }
            }
            SessionEvent::Reply(id, result) => {
                if let Some(names) = self.revoking.remove(id) {
                    self.revoked(&names, result, cx);
                }
            }
            SessionEvent::Pushed(Push::SessionOpened(s)) => {
                if !self.sessions.iter().any(|r| r.id == s.id) {
                    let at = usize::from(self.sessions.first().is_some_and(|r| r.this_device));
                    self.sessions.insert(at, Row::new(s, now_ms()));
                    self.rebuild(cx);
                    cx.notify();
                }
            }
            SessionEvent::Pushed(Push::SessionRevoked { id }) => {
                let before = self.sessions.len();
                self.sessions.retain(|r| r.id != *id || r.this_device);
                if self.sessions.len() != before {
                    self.rebuild(cx);
                    cx.notify();
                }
            }
            // A new connection (signed in again, or back online): fresh.
            SessionEvent::Welcome(_) => self.refetch(cx),
            _ => {}
        }
    }

    fn failed_to_load(&mut self, why: &str, cx: &mut Context<Self>) {
        if self.sessions.is_empty() {
            self.fetch = Fetch::Failed;
        }
        self.notice = Some(format!("Couldn't load your sessions: {why}").into());
        cx.notify();
    }

    fn revoked(
        &mut self,
        names: &[String],
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) {
        if let Err(e) = result {
            let what = match names {
                [one] => one.clone(),
                _ => "your other sessions".to_owned(),
            };
            self.notice = Some(format!("Couldn't sign out {what}: {}", e.message()).into());
            // Put back what is still signed in.
            self.refetch(cx);
            cx.notify();
        }
    }

    fn rebuild(&mut self, cx: &mut App) {
        let active = self.list.active();
        let labels = self
            .sessions
            .iter()
            .map(|s| SharedString::from(s.device.clone()))
            .collect();
        self.list = RovingList::new(labels, false, cx);
        self.list
            .select(active.min(self.sessions.len().saturating_sub(1)));
        self.revoke_buttons = self.sessions.iter().map(|_| stop(cx)).collect();
    }

    /// Where people sign in, for the advice ("idm-dev.bitbound.app").
    fn identity_host(cx: &App) -> SharedString {
        match kizuna_session::session(cx) {
            Some(session) if session.read(cx).is_live() => session
                .read(cx)
                .identity_host()
                .map_or_else(|| "your sign-in page".into(), |h| h.to_owned().into()),
            _ => kizuna_client_core::mock::IDENTITY_HOST.into(),
        }
    }

    /// Asks, then revokes session `ix` (not this device).
    pub fn confirm_revoke(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.sessions.get(ix).cloned() else {
            return;
        };
        if s.this_device {
            return;
        }
        let host = Self::identity_host(cx);
        let id = s.id.clone();
        let dialog = self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            move |window, cx| {
                let d = Dialog::new("Revoke this session?", Shape::Centre, cx)
                    .body(format!(
                        "{} will be signed out at once. Signing in there again needs your passkey or password at {host}.",
                        s.described()
                    ))
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary).initial(),
                        cx,
                    )
                    .action(
                        DialogAction::new("revoke", "Revoke session", ButtonStyle::Danger),
                        cx,
                    )
                    .alert();
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe_in(&dialog, window, move |v, _, e: &DialogEvent, window, cx| {
            let DialogEvent::Action(action) = e;
            if action == "revoke" {
                v.revoke(RevokeTarget::One(id.clone()), window, cx);
            }
        });
        self.dialog.keep(acted);
    }

    /// Asks, then signs out every session but this device.
    pub fn confirm_sign_out_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.sessions.iter().filter(|s| !s.this_device).count();
        if n == 0 {
            return;
        }
        let dialog = self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            move |window, cx| {
                let what = if n == 1 {
                    "Your other session".to_owned()
                } else {
                    format!("Your {n} other sessions")
                };
                let d = Dialog::new("Sign out of all other sessions?", Shape::Centre, cx)
                    .body(format!(
                        "{what} will be signed out at once. You stay signed in on this device."
                    ))
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary).initial(),
                        cx,
                    )
                    .action(
                        DialogAction::new(
                            "sign-out",
                            "Sign out other sessions",
                            ButtonStyle::Danger,
                        ),
                        cx,
                    )
                    .alert();
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe_in(&dialog, window, move |v, _, e: &DialogEvent, window, cx| {
            let DialogEvent::Action(action) = e;
            if action == "sign-out" {
                v.revoke(RevokeTarget::AllOthers, window, cx);
            }
        });
        self.dialog.keep(acted);
    }

    /// Takes the sessions off the list and tells the server.
    fn revoke(&mut self, target: RevokeTarget, window: &mut Window, cx: &mut Context<Self>) {
        let goes = |s: &Row| {
            !s.this_device
                && match &target {
                    RevokeTarget::One(id) => s.id == *id,
                    RevokeTarget::AllOthers => true,
                }
        };
        let gone: Vec<String> = self
            .sessions
            .iter()
            .filter(|s| goes(s))
            .map(|s| s.device.clone())
            .collect();
        if gone.is_empty() {
            return;
        }
        self.sessions.retain(|s| !goes(s));
        self.rebuild(cx);
        self.notice = Some(match gone.as_slice() {
            [one] => format!("{one} was signed out.").into(),
            _ => format!("{} sessions were signed out.", gone.len()).into(),
        });
        if let Some(session) = kizuna_session::session(cx) {
            let sent = session.update(cx, |s, cx| s.send(Command::RevokeSessions(target), cx));
            self.revoking.insert(sent, gone);
        }
        // After the dialog has closed (and given focus back to what is gone).
        cx.defer_in(window, |v, window, cx| {
            let at = v.list.active();
            v.list.focus(at, window, cx);
            cx.notify();
        });
        cx.notify();
    }

    fn row(&self, ix: usize, s: &Row, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let handle = self.list.handle(ix);
        focus::name_with(&handle, || format!("session:{}", s.device), cx);
        let active = ix == self.list.active();
        let revoke = self.revoke_buttons[ix].clone().tab_stop(active);
        let device = s.device.clone();
        list_item(("session", ix), Role::ListItem, label(s))
            .density(Density::Tall)
            .focusable(&handle)
            .debug_selector(move || format!("session-{device}"))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.sessions.len())
            .on_click(cx.listener(move |v, _, w, cx| v.confirm_revoke(ix, w, cx)))
            .child(media::icon_tile(
                Icon::Monitor,
                36.0,
                Tone::Neutral,
                false,
                &theme,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(text::strong(s.device.clone(), &theme).truncate())
                    .child(text::meta(
                        [s.app.clone(), s.place.clone(), s.active.clone()],
                        &theme,
                    )),
            )
            .child(if s.this_device {
                badge::tag("This device", Tone::Accent, &theme).into_any_element()
            } else {
                button(
                    ("revoke", ix),
                    "Revoke",
                    ButtonStyle::Secondary,
                    &revoke,
                    &theme,
                )
                .compact()
                .aria_label(format!("Revoke {}", s.device))
                .on_click(cx.listener(move |v, _, w, cx| {
                    cx.stop_propagation();
                    v.confirm_revoke(ix, w, cx);
                }))
                .into_any_element()
            })
    }
}

impl Render for SessionSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.list.sync(window);
        let theme = cx.theme().clone();
        let host = Self::identity_host(cx);
        let rows: Vec<_> = self
            .sessions
            .clone()
            .iter()
            .enumerate()
            .map(|(ix, s)| self.row(ix, s, cx).into_any_element())
            .collect();
        let list = focus::roving(
            card::list_box("sessions", "Sessions", &theme).children(rows),
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |_, _, _, cx| cx.notify(),
            cx,
        );
        let others = self.sessions.iter().filter(|s| !s.this_device).count();
        let this = cx.entity().downgrade();
        let frame = screen::frame("settings.sessions", "your sessions", cx).h_auto();
        // Developer → Screen state wins over the list's own.
        let fetch = if screen::forced(cx).is_some() {
            &Fetch::Ready
        } else {
            &self.fetch
        };
        let frame = match fetch {
            Fetch::Loading => frame.state(ScreenState::Loading),
            Fetch::Failed => frame.state(ScreenState::Error).on_retry(move |_, cx| {
                let _ = this.update(cx, |v, cx| v.refetch(cx));
            }),
            Fetch::Ready => frame,
        };
        frame
            .child(
                common::body()
                    .child(
                        heading::section(
                            "sessions-group",
                            "Where you're signed in",
                            Some(
                                format!(
                                    "Revoke anything you don't recognise, then change your password or remove the passkey in your account at {host}."
                                )
                                .into(),
                            ),
                            &theme,
                        )
                        .child(list)
                        .when_some(self.notice.clone(), |d, n| {
                            d.child(
                                status::live_line("sessions-notice", n, Tone::Neutral, &theme)
                                    .debug_selector(|| "sessions-notice".into()),
                            )
                        }),
                    )
                    .child(
                        heading::section(
                            "sessions-all",
                            "Everywhere else",
                            Some("Signs out every session except this device.".into()),
                            &theme,
                        )
                        .child(
                            div().flex().child(
                                button(
                                    "sign-out-all",
                                    "Sign out of all other sessions",
                                    ButtonStyle::Secondary,
                                    &self.sign_out_all,
                                    &theme,
                                )
                                .disabled(others == 0)
                                .on_click(cx.listener(|v, _, w, cx| v.confirm_sign_out_all(w, cx))),
                            ),
                        ),
                    ),
            )
            .children(self.dialog.render())
    }
}
