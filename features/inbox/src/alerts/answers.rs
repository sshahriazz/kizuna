//! Answers to alerts: the OS's (a click on a notification, or one of its buttons) and the
//! toast's, which do the same things.
//!
//! The OS hands a click over as soon as the app listens, which on macOS is what a click that
//! *started* the app waits for: so the app listens from its start ([`listen`]), and an answer
//! that comes before the main window's [`Alerts`] exists, or before anyone is signed in, is
//! kept until then.

use gpui::{App, Context, Global, SystemNotificationResponse, WeakEntity};
use kizuna_client_core::backend::NotificationTarget;
use kizuna_client_engine::ReadStateIntent;
use kizuna_client_view::inbox::tag::Tag;
use kizuna_client_view::inbox::words;
use kizuna_session::Intent;
use kizuna_ui_kit::overlay::toast;

use super::{Alerts, AlertsEvent};

/// The action ids on a posted notification.
pub(super) const READ: &str = "read";
pub(super) const REPLY: &str = "reply";

/// The most answers kept for a window to come (nobody clicks more on the way in).
const WAITING: usize = 8;

/// Who answers, and what waits for them.
#[derive(Default)]
struct Answers {
    alerts: Option<WeakEntity<Alerts>>,
    waiting: Vec<SystemNotificationResponse>,
}

impl Global for Answers {}

/// Listens for the OS's answers, from the app's start.
pub(crate) fn listen(cx: &mut App) {
    cx.on_system_notification_response(|response, cx| {
        let answers = cx.default_global::<Answers>();
        if let Some(alerts) = answers.alerts.as_ref().and_then(WeakEntity::upgrade) {
            alerts.update(cx, |alerts, cx| alerts.answered(&response, cx));
        } else {
            wait(&mut answers.waiting, response);
        }
    });
}

/// `alerts` answers from now on; what waited for it.
pub(super) fn adopt(
    alerts: WeakEntity<Alerts>,
    cx: &mut Context<Alerts>,
) -> Vec<SystemNotificationResponse> {
    listen(cx);
    let answers = cx.default_global::<Answers>();
    answers.alerts = Some(alerts);
    std::mem::take(&mut answers.waiting)
}

fn wait(waiting: &mut Vec<SystemNotificationResponse>, response: SystemNotificationResponse) {
    if waiting.len() >= WAITING {
        waiting.remove(0);
    }
    waiting.push(response);
}

impl Alerts {
    /// The answers from before this window, or before anyone was signed in.
    pub(super) fn answer_early(&mut self, cx: &mut Context<Self>) {
        for response in std::mem::take(&mut self.early) {
            self.answered(&response, cx);
        }
    }

    /// The OS says a notification was pressed, or one of its buttons.
    fn answered(&mut self, response: &SystemNotificationResponse, cx: &mut Context<Self>) {
        let text = response.tag.as_ref();
        let action = response.action_id.as_deref();
        let tag = Tag::parse(text);
        let me = self.session.read(cx).engine().me();
        if me.is_none() && tag.is_some_and(|t| t.me.is_some()) {
            // Not signed in yet: who it is for is known then.
            wait(&mut self.early, response.clone());
            return;
        }
        self.posted.retain(|n| n.tag != text);
        if self.gone.iter().any(|g| g == text) || tag.is_some_and(|t| t.me != me) {
            // Another account's: not this one's to mark or open.
            if action != Some(READ) {
                cx.activate(true);
                self.say(words::OPEN_OTHER_ACCOUNT, cx);
            }
            return;
        }
        match (action, tag) {
            (Some(READ), tag) => {
                if let Some(tag) = tag {
                    self.mark_read(&tag, cx);
                }
                cx.dismiss_system_notification(text).detach();
            }
            // Reply, or the notification itself: where it happened, in front (a summary, or an
            // invite: the inbox).
            (action, tag) => {
                cx.activate(true);
                cx.emit(AlertsEvent::Open {
                    to: tag.map(|t| t.to),
                    reply: action == Some(REPLY),
                });
            }
        }
    }

    /// Mark as read: the notification, and its conversation up to the message.
    pub(super) fn mark_read(&self, tag: &Tag, cx: &mut Context<Self>) {
        if let Some(id) = tag.notification {
            let target = NotificationTarget::Ids(vec![id]);
            self.intent(
                Intent::ReadState(ReadStateIntent::SetNotificationsRead { target, read: true }),
                cx,
            );
        }
        if tag.seq > 0 {
            let (channel, seq) = (tag.to.conversation, tag.seq);
            self.intent(
                Intent::ReadState(ReadStateIntent::MarkRead { channel, seq }),
                cx,
            );
        }
    }

    /// Says `sentence` in the window.
    fn say(&self, sentence: &'static str, cx: &mut Context<Self>) {
        self.toaster.update(cx, |t, cx| {
            t.push(toast(sentence), cx);
        });
    }
}
