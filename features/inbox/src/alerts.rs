//! OS notifications (slice 13.2; docs/04 §9.11 "OS notification: drawn by the OS"): each alert
//! the server sends is posted through GPUI's system notifications when this device's half of
//! `should_notify` agrees (desktop notifications on here, its conversation not open and
//! focused, not muted, do not disturb not holding it, read in the schedule's own zone).
//! Posted with its tag, so the same alert again replaces it, and kept by it to answer the OS:
//! "Mark as read" marks it read (and its conversation up to it) and takes it away; "Reply" and
//! a click bring the app forward and open where it happened (a summary, or one no longer kept,
//! opens the inbox). Signing out, someone else signing in, or the window closing takes every
//! notification posted away; the OS's answers to those are ignored.
//!
//! It also asks for the inbox's counts and the notification preferences once someone is
//! signed in, so the sidebar's count, the bells and the schedule are right from the start (the
//! engine fetches them again after every reconnect).

use std::collections::VecDeque;
use std::rc::Rc;

use gpui::{
    App, Context, Entity, EventEmitter, SystemNotification, SystemNotificationAction,
    SystemNotificationResponse,
};
use kizuna_client_core::backend::{Alert, ChannelId, NotificationTarget, PersonId};
use kizuna_client_engine::ReadStateIntent;
use kizuna_client_view::inbox::notice::{Notice, notice};
use kizuna_client_view::inbox::{Target, words};
use kizuna_session::{Intent, Session, SessionEvent};

use crate::clock::Clock;
use crate::device;

/// The conversations open and focused now (the shell's: its window active, the channel
/// shown, and a thread open beside it); none while the window isn't.
pub type Focused = Rc<dyn Fn(&App) -> Vec<ChannelId>>;

/// What the OS's answers ask of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertsEvent {
    /// Bring the app forward and show where it happened (`None`: the inbox).
    Open(Option<Target>),
}

/// The action ids on a posted notification.
const READ: &str = "read";
const REPLY: &str = "reply";
/// How many posted notifications are kept to answer the OS (older ones age out there too).
const KEPT: usize = 64;
/// What a notification is titled when nothing names who or where (the OS shows the app's name
/// beside it anyway).
const APP: &str = "Kizuna";

/// The app's OS notifications. Make one with `cx.new` and [`Alerts::new`] when the main window
/// opens; keep it for the window's life.
pub struct Alerts {
    session: Entity<Session>,
    focused: Focused,
    /// The notices posted, oldest first, by tag.
    shown: VecDeque<Notice>,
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

impl Alerts {
    pub fn new(session: Entity<Session>, focused: Focused, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe(
            &session,
            |alerts, _, event: &SessionEvent, cx| match event {
                SessionEvent::Alert(alert) => alerts.alerted(alert, cx),
                SessionEvent::Invitations => alerts.invited(cx),
                SessionEvent::Account => {
                    alerts.account_changed(cx);
                    alerts.fetch(cx);
                }
                _ => {}
            },
        );
        // The window closing: nothing it posted is left behind.
        let release = cx.on_release(|alerts: &mut Self, cx| {
            for notice in alerts.shown.drain(..) {
                cx.dismiss_system_notification(&notice.tag).detach();
            }
        });
        let me = cx.weak_entity();
        cx.on_system_notification_response(move |response, cx| {
            let _ = me.update(cx, |alerts, cx| alerts.answered(&response, cx));
        });
        let mut alerts = Self {
            session,
            focused,
            shown: VecDeque::new(),
            asked_for: None,
            gone: VecDeque::new(),
            invites_seen: None,
            _session: events,
            _release: release,
        };
        alerts.fetch(cx);
        alerts
    }

    /// The notices posted and not yet answered, oldest first (tests).
    pub fn shown(&self) -> impl Iterator<Item = &Notice> {
        self.shown.iter()
    }

    fn intent(&self, intent: Intent, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }

    /// Signed out, or someone else signed in: the notices posted for whoever was are taken
    /// away, and the OS's answers to them ignored.
    fn account_changed(&mut self, cx: &mut Context<Self>) {
        let me = self.session.read(cx).engine().me();
        if self.asked_for.is_none() || me == self.asked_for {
            return;
        }
        self.asked_for = None;
        self.invites_seen = None;
        for notice in self.shown.drain(..) {
            cx.dismiss_system_notification(&notice.tag).detach();
            if self.gone.len() >= KEPT {
                self.gone.pop_front();
            }
            self.gone.push_back(notice.tag);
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

    /// The invites changed: each one new since the list was first in is posted, as an alert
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
            self.post(&alert, notice, cx);
        }
    }

    /// The server's alert: posted if this device agrees.
    fn alerted(&mut self, alert: &Alert, cx: &mut Context<Self>) {
        let notice = notice(self.session.read(cx).engine(), alert);
        self.post(alert, notice, cx);
    }

    /// Posts `notice` for `alert` if this device agrees.
    fn post(&mut self, alert: &Alert, notice: Notice, cx: &mut Context<Self>) {
        let clock = Clock::current(cx);
        let focused = (self.focused)(cx);
        let desktop = device::desktop(cx);
        let post = {
            let engine = self.session.read(cx).engine();
            let local = engine
                .notifications()
                .prefs()
                .schedule
                .as_ref()
                .and_then(|s| clock.local_in(&s.timezone));
            engine.should_notify(alert, &focused, desktop, clock.now_ms(), local)
        };
        if !post {
            return;
        }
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
        let title = if notice.title.is_empty() {
            APP.to_owned()
        } else {
            notice.title.clone()
        };
        cx.show_system_notification(SystemNotification {
            tag: notice.tag.clone().into(),
            title: title.into(),
            body: notice.body.clone().into(),
            actions,
        });
        self.shown.retain(|n| n.tag != notice.tag);
        if self.shown.len() >= KEPT {
            self.shown.pop_front();
        }
        self.shown.push_back(notice);
    }

    /// The OS says a notification was pressed, or one of its buttons.
    fn answered(&mut self, response: &SystemNotificationResponse, cx: &mut Context<Self>) {
        let tag = response.tag.as_ref();
        if self.gone.iter().any(|g| g == tag) {
            // Another account's: not this one's to mark or open.
            return;
        }
        let Some(at) = self.shown.iter().position(|n| n.tag == tag) else {
            // One no longer kept (older, or from before a restart): the inbox, in front.
            if response.action_id.as_deref() != Some(READ) {
                cx.activate(true);
                cx.emit(AlertsEvent::Open(None));
            }
            return;
        };
        let Some(notice) = self.shown.remove(at) else {
            return;
        };
        if response.action_id.as_deref() == Some(READ) {
            if let Some(id) = notice.notification {
                let target = NotificationTarget::Ids(vec![id]);
                self.intent(
                    Intent::ReadState(ReadStateIntent::SetNotificationsRead { target, read: true }),
                    cx,
                );
            }
            if let Some((channel, seq)) = notice.read_to {
                self.intent(
                    Intent::ReadState(ReadStateIntent::MarkRead { channel, seq }),
                    cx,
                );
            }
            cx.dismiss_system_notification(&notice.tag).detach();
            return;
        }
        // Reply, or the notification itself: where it happened, in front.
        cx.activate(true);
        cx.emit(AlertsEvent::Open(notice.target));
    }
}
