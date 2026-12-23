//! Alerts (slice 13.2; docs/04 §9.11): each alert the server sends is shown once, if this
//! device's half of `should_notify` agrees (desktop notifications on here, its conversation
//! not open and in front, not muted, do not disturb not holding it, read in the schedule's
//! own zone). Where depends on where the person is: the window in front and in use, as a toast
//! in it ([`toast`], G155); else by the OS, through GPUI's system notifications. Never both,
//! and the same alert sent again (a connection taken up again) is not shown again.
//!
//! - **Mark as read** marks it read (and its conversation up to it) and takes it away;
//!   **Reply** and a click bring the app forward and open where it happened, Reply with the
//!   composer ready (a summary or an invite opens the Inbox).
//! - **From whom.** An alert from someone whose name isn't known here waits for it ([`held`],
//!   G157), a moment at most.
//! - **The OS's answers** come back with the notification's tag alone, which says whose it is
//!   and what it is about, so one posted before a restart still opens; the click that started
//!   the app is kept until this window listens ([`answers`]).
//! - Signing out, someone else signing in, or the window closing takes every notification
//!   posted away; an answer to one of another account's opens nothing.
//!
//! It also asks for the inbox's counts and the notification preferences once someone is
//! signed in, so the sidebar's count, the bells and the schedule are right from the start (the
//! engine fetches them again after every reconnect).

pub(crate) mod answers;
mod held;
mod toast;

use std::collections::VecDeque;
use std::rc::Rc;

use gpui::{
    App, Context, Entity, EventEmitter, SystemNotification, SystemNotificationAction,
    SystemNotificationResponse,
};
use kizuna_client_core::backend::{Alert, ChannelId, PersonId};
use kizuna_client_engine::ReadStateIntent;
use kizuna_client_view::inbox::notice::{Notice, awaits_name, notice};
use kizuna_client_view::inbox::{Destination, words};
use kizuna_session::{Intent, Session, SessionEvent};
use kizuna_ui_kit::overlay::Toaster;

use crate::clock::Clock;
use crate::device;
use answers::{READ, REPLY};
use held::Held;

/// What the window shows and whether anyone is at it, the shell's to know.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InView {
    /// The conversations open and focused now (its window active, the channel shown, and a
    /// thread open beside it); none while the window isn't.
    pub open: Vec<ChannelId>,
    /// The window is in front and was used just now: an alert shows in it.
    pub in_use: bool,
}

/// Reads [`InView`] now.
pub type Watching = Rc<dyn Fn(&App) -> InView>;

/// What answering an alert asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertsEvent {
    /// Bring the app forward and show where it happened (`None`: the inbox); `reply`: with the
    /// composer ready.
    Open {
        to: Option<Destination>,
        reply: bool,
    },
}

/// How many alerts are remembered: posted (to take them away) and shown (not to show again).
const KEPT: usize = 64;

/// The app's alerts. Make one with `cx.new` and [`Alerts::new`] when the main window opens;
/// keep it for the window's life.
pub struct Alerts {
    session: Entity<Session>,
    watching: Watching,
    toaster: Entity<Toaster>,
    /// The notices the OS was given, oldest first.
    posted: VecDeque<Notice>,
    /// The tags of the alerts shown, either way (newest last).
    told: VecDeque<String>,
    /// The alerts shown in the window, to take them away.
    toasts: toast::Shown,
    held: Held,
    /// Answers from before anyone was signed in here (the click that started the app).
    early: Vec<SystemNotificationResponse>,
    /// Whom the inbox and the preferences were asked for (and the notices posted are for).
    asked_for: Option<PersonId>,
    /// The tags of notices taken away with an account (newest last): their answers ignored.
    gone: VecDeque<String>,
    /// The invites known (G27), once the first list is in: one not among them is new.
    invites_seen: Option<Vec<String>>,
    _session: gpui::Subscription,
    _release: gpui::Subscription,
}

impl EventEmitter<AlertsEvent> for Alerts {}

/// Adds `item` to `kept`, the oldest going past [`KEPT`].
fn keep<T>(kept: &mut VecDeque<T>, item: T) {
    if kept.len() >= KEPT {
        kept.pop_front();
    }
    kept.push_back(item);
}

impl Alerts {
    /// The alerts of `session`, those in the window shown by `toaster`.
    pub fn new(
        session: Entity<Session>,
        watching: Watching,
        toaster: Entity<Toaster>,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = cx.subscribe(
            &session,
            |alerts, _, event: &SessionEvent, cx| match event {
                SessionEvent::Alert(alert) => alerts.alerted(alert, cx),
                SessionEvent::People => alerts.names_came(cx),
                SessionEvent::Invitations => alerts.invited(cx),
                SessionEvent::Account => {
                    alerts.account_changed(cx);
                    alerts.fetch(cx);
                    alerts.answer_early(cx);
                }
                _ => {}
            },
        );
        // The window closing: nothing it posted is left behind.
        let release = cx.on_release(|alerts: &mut Self, cx| {
            for notice in alerts.posted.drain(..) {
                cx.dismiss_system_notification(&notice.tag).detach();
            }
        });
        let early = answers::adopt(cx.weak_entity(), cx);
        let mut alerts = Self {
            session,
            watching,
            toaster,
            posted: VecDeque::new(),
            told: VecDeque::new(),
            toasts: toast::Shown::default(),
            held: Held::default(),
            early,
            asked_for: None,
            gone: VecDeque::new(),
            invites_seen: None,
            _session: events,
            _release: release,
        };
        alerts.fetch(cx);
        // Once the window that made this listens to it.
        let me = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = me.update(cx, |alerts, cx| alerts.answer_early(cx));
        });
        alerts
    }

    /// The notices posted through the OS and not yet answered, oldest first (tests).
    pub fn posted(&self) -> impl Iterator<Item = &Notice> {
        self.posted.iter()
    }

    fn intent(&self, intent: Intent, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }

    /// Signed out, or someone else signed in: the notices shown for whoever was are taken
    /// away, and the OS's answers to them ignored.
    fn account_changed(&mut self, cx: &mut Context<Self>) {
        let me = self.session.read(cx).engine().me();
        if self.asked_for.is_none() || me == self.asked_for {
            return;
        }
        self.asked_for = None;
        self.invites_seen = None;
        self.told.clear();
        self.held.clear();
        self.take_toasts_away(cx);
        for notice in self.posted.drain(..) {
            cx.dismiss_system_notification(&notice.tag).detach();
            keep(&mut self.gone, notice.tag);
        }
    }

    /// Someone (else) is signed in: their inbox's first page (its counts) and their
    /// preferences, unless asked already.
    fn fetch(&mut self, cx: &mut Context<Self>) {
        let (me, wanted, prefs_wanted) = {
            let engine = self.session.read(cx).engine();
            let store = engine.notifications();
            (engine.me(), store.wanted(), store.prefs_wanted())
        };
        if me.is_none() || me == self.asked_for {
            return;
        }
        self.asked_for = me;
        if !wanted {
            let kind = None;
            self.intent(
                Intent::ReadState(ReadStateIntent::FetchNotifications { kind }),
                cx,
            );
        }
        if !prefs_wanted {
            self.intent(
                Intent::ReadState(ReadStateIntent::FetchNotificationPrefs),
                cx,
            );
        }
        // The Inbox's invites row, and each new one posted (G27).
        crate::invites::want(&self.session, cx);
    }

    /// The invites changed: each one new since the list was first in is shown, as an alert
    /// is (desktop notifications on here, do not disturb not holding it). The first list is
    /// only noted: it holds what the person may have seen already.
    fn invited(&mut self, cx: &mut Context<Self>) {
        let (loaded, list) = {
            let store = self.session.read(cx).invitations();
            (store.loaded(), store.list().to_vec())
        };
        if !loaded {
            return;
        }
        let codes: Vec<String> = list.iter().map(|i| i.code.clone()).collect();
        let Some(seen) = self.invites_seen.replace(codes) else {
            return;
        };
        for invite in list.iter().filter(|i| !seen.contains(&i.code)) {
            let (alert, notice) = kizuna_client_view::inbox::invites::notice(invite);
            self.show(&alert, notice, cx);
        }
    }

    /// The server's alert: shown now, or once the name it waits for is in.
    fn alerted(&mut self, alert: &Alert, cx: &mut Context<Self>) {
        if awaits_name(self.session.read(cx).engine(), alert) {
            self.hold(alert.clone(), cx);
        } else {
            self.tell(alert, cx);
        }
    }

    /// Shows `alert`, with the names known now.
    fn tell(&mut self, alert: &Alert, cx: &mut Context<Self>) {
        let notice = notice(self.session.read(cx).engine(), alert);
        self.show(alert, notice, cx);
    }

    /// Shows `notice` for `alert` if this device agrees, once: in the window while it is in
    /// use, else through the OS.
    fn show(&mut self, alert: &Alert, notice: Notice, cx: &mut Context<Self>) {
        let clock = Clock::current(cx);
        let view = (self.watching)(cx);
        let desktop = device::desktop(cx);
        let agreed = {
            let engine = self.session.read(cx).engine();
            let local = engine
                .notifications()
                .prefs()
                .schedule
                .as_ref()
                .and_then(|s| clock.local_in(&s.timezone));
            engine.should_notify(alert, &view.open, desktop, clock.now_ms(), local)
        };
        if !agreed || self.told.contains(&notice.tag) {
            return;
        }
        keep(&mut self.told, notice.tag.clone());
        if view.in_use {
            self.show_here(notice, cx);
        } else {
            self.post(notice, cx);
        }
    }

    /// Hands `notice` to the OS.
    fn post(&mut self, notice: Notice, cx: &mut Context<Self>) {
        let mut actions = Vec::new();
        if notice.mark_read {
            actions.push(SystemNotificationAction {
                id: READ.into(),
                label: words::MARK_AS_READ.into(),
            });
        }
        if notice.reply {
            actions.push(SystemNotificationAction {
                id: REPLY.into(),
                label: words::REPLY.into(),
            });
        }
        cx.show_system_notification(SystemNotification {
            tag: notice.tag.clone().into(),
            title: notice.title.clone().into(),
            body: notice.body.clone().into(),
            actions,
        });
        keep(&mut self.posted, notice);
    }
}
