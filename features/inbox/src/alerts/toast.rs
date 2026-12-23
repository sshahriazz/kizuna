//! The alert in the window (G155; docs/04 §9.11 "the in-app preview is a toast", the sample's
//! `os.rs`): who and where over two lines of their words, their picture, Mark as read and
//! Reply; a click on the words opens it. The kit's toast never takes focus, is read out once
//! as it comes, leaves by itself, and Esc in it dismisses it.
//!
//! "Preview a notification" in the Inbox shows one the same way, about nobody real: its
//! buttons only close it.

use gpui::{Context, IntoElement as _};
use kizuna_client_view::inbox::notice::Notice;
use kizuna_client_view::inbox::tag::Tag;
use kizuna_client_view::inbox::words;
use kizuna_ui_kit::avatar::{Person, avatar};
use kizuna_ui_kit::overlay::{Toast, ToastId, toast};

use super::{Alerts, AlertsEvent};

/// The toasts shown for alerts, and the preview's (the kit keeps three at most).
#[derive(Default)]
pub(super) struct Shown {
    alerts: Vec<ToastId>,
    preview: Option<ToastId>,
}

/// How many are remembered: as many as the kit shows.
const MOST: usize = 3;

/// `body` from someone (`id`, `name`), titled `title`.
fn from_someone(title: String, body: String, id: String, name: String) -> Toast {
    toast(body).title(title).leading(move |_, _| {
        avatar("alert-face", &Person::new(&id, name.clone()))
            .decorative()
            .into_any_element()
    })
}

impl Alerts {
    /// Shows `notice` in the window.
    pub(super) fn show_here(&mut self, notice: Notice, cx: &mut Context<Self>) {
        let me = cx.weak_entity();
        let open = move |reply: bool| {
            let me = me.clone();
            let to = notice.to;
            move |_: &mut gpui::Window, cx: &mut gpui::App| {
                let _ = me.update(cx, |_, cx| cx.emit(AlertsEvent::Open { to, reply }));
            }
        };
        let name = notice.from.and_then(|person| {
            let known = self.session.read(cx).engine().people().get(person)?;
            Some((person.to_string(), known.name()))
        });
        let mut made = match name {
            Some((id, name)) => from_someone(notice.title, notice.body, id, name),
            None => toast(notice.body).title(notice.title),
        };
        if let Some(tag) = Tag::parse(&notice.tag).filter(|_| notice.mark_read) {
            let me = cx.weak_entity();
            made = made.other_action(words::MARK_AS_READ, move |_, cx| {
                let _ = me.update(cx, |alerts, cx| alerts.mark_read(&tag, cx));
            });
        }
        // What a click opens is a button's too: Reply's place, or the Inbox.
        made = if notice.reply {
            made.action(words::REPLY, open(true))
        } else {
            made.action(words::OPEN_INBOX, open(false))
        };
        let id = self
            .toaster
            .update(cx, |t, cx| t.push(made.on_open(open(false)), cx));
        if self.toasts.alerts.len() >= MOST {
            self.toasts.alerts.remove(0);
        }
        self.toasts.alerts.push(id);
    }

    /// "Preview a notification": the sample's, in place of one still showing.
    pub fn preview(&mut self, cx: &mut Context<Self>) {
        let you = {
            let engine = self.session.read(cx).engine();
            engine.account().map(|a| a.principal.username.clone())
        };
        let made = from_someone(
            words::PREVIEW_TITLE.to_owned(),
            words::preview(you.as_deref().unwrap_or_default()),
            words::PREVIEW_PERSON.to_owned(),
            words::PREVIEW_NAME.to_owned(),
        )
        .other_action(words::MARK_AS_READ, |_, _| {})
        .action(words::REPLY, |_, _| {});
        let last = self.toasts.preview.take();
        let id = self.toaster.update(cx, |t, cx| {
            if let Some(last) = last {
                t.dismiss(last, cx);
            }
            t.push(made, cx)
        });
        self.toasts.preview = Some(id);
    }

    /// Every alert showing in the window goes (another account).
    pub(super) fn take_toasts_away(&mut self, cx: &mut Context<Self>) {
        let shown = std::mem::take(&mut self.toasts);
        self.toaster.update(cx, |t, cx| {
            for id in shown.alerts.into_iter().chain(shown.preview) {
                t.dismiss(id, cx);
            }
        });
    }
}
