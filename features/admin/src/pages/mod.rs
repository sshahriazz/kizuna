//! Workspace settings' pages: each its own view, laid out as a settings page (docs/04 §5: at
//! most `layout-content-max` wide and centred, its title and intro, then its sections), and
//! the parts they share: the minute, and the commands a page sent with what failed.

mod audit;
mod audit_export;
mod channel_access;
mod channel_access_parts;
mod finder;
mod form;
mod invites;
mod invites_create;
mod keyed;
mod members;
mod members_ask;
mod members_keys;
mod members_view;
mod moderation;
mod moderation_parts;
pub(crate) mod overview;
mod overview_icon;
mod overview_owner;
mod overview_parts;
mod roles;
mod roles_editor;
mod roles_list;
mod screening;
mod soon;

use std::sync::Arc;
use std::time::Duration;

use gpui::{AnyView, App, AppContext as _, Context, Entity, Task, Window};
use kizuna_client_view::admin::{Page, words as w};
use kizuna_client_view::channel::Calendar;
use kizuna_session::{CommandId, Intent, Outcome, Session, SessionEvent, WorkspaceId};
use kizuna_ui_kit::form::TextField;
use kizuna_ui_kit::heading::page_title;
use kizuna_ui_kit::layout::{PageBody, page_body};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;

use crate::clock::Clock;

/// `page`'s view, for `workspace`.
pub(crate) fn make<V: 'static>(
    page: Page,
    session: &Entity<Session>,
    workspace: WorkspaceId,
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyView {
    let s = session.clone();
    let w = workspace;
    match page {
        Page::Overview => cx
            .new(|cx| overview::OverviewPage::new(s, w, window, cx))
            .into(),
        Page::Roles => cx.new(|cx| roles::RolesPage::new(s, w, window, cx)).into(),
        Page::Members => cx.new(|cx| members::MembersPage::new(s, w, cx)).into(),
        Page::ChannelAccess => cx
            .new(|cx| channel_access::ChannelAccessPage::new(s, w, cx))
            .into(),
        Page::Invites => cx
            .new(|cx| invites::InvitesPage::new(s, w, window, cx))
            .into(),
        Page::Screening => cx.new(|cx| screening::ScreeningPage::new(s, w, cx)).into(),
        Page::Moderation => cx
            .new(|cx| moderation::ModerationPage::new(s, w, cx))
            .into(),
        Page::AuditLog => cx.new(|cx| audit::AuditPage::new(s, w, window, cx)).into(),
        Page::Retention
        | Page::LegalHolds
        | Page::Ediscovery
        | Page::Integrations
        | Page::Agents => cx.new(|_| soon::SoonPage::new(page)).into(),
    }
}

/// `page`'s body: its title (the page's heading) and its intro, then what the caller adds.
pub(crate) fn body(page: Page) -> PageBody {
    page_body(("admin-body", page.index()))
        .child(page_title(("admin-title", page.index()), page.title()).intro(page.intro()))
}

/// The minute it is now (as Unix ms, the start of the minute) and the person's calendar.
pub(crate) fn now(cx: &App) -> (i64, Arc<Calendar>) {
    let clock = Clock::current(cx);
    let ms = clock.now_ms();
    (ms - ms.rem_euclid(60_000), Arc::clone(clock.calendar()))
}

/// Calls `tick` as each minute turns, while the view lives (so "until 15:00" runs out).
pub(crate) fn minutes<V: 'static>(
    cx: &mut Context<V>,
    tick: fn(&mut V, &mut Context<V>),
) -> Task<()> {
    cx.spawn(async move |view, cx| {
        loop {
            let wait = cx.update(|cx| Clock::current(cx).until_next_minute());
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            if view.update(cx, tick).is_err() {
                break;
            }
        }
    })
}

/// The changes a page sent and are on their way, and why the last one failed (the server's
/// words, or the reason it was refused before it went). A change sent from a place on the page
/// (a role's box, a held message's line, the members' action bar) says its failure there,
/// beside the control that sent it ([`Changes::error_at`]); the rest at the top of the page
/// ([`Changes::error`]).
#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// Each change on its way, and the place it was sent from (`None`: the page).
    sent: Vec<(CommandId, Option<SharedString>)>,
    pub(crate) failure: Option<SharedString>,
    /// Where the failure is said (`None`: at the top of the page).
    at: Option<SharedString>,
}

impl Changes {
    /// Sends `intent`; its id if it went. A failure is said at the top of the page.
    pub(crate) fn send<V: 'static>(
        &mut self,
        session: &Entity<Session>,
        intent: Intent,
        cx: &mut Context<V>,
    ) -> Option<CommandId> {
        self.send_from(None, session, intent, cx)
    }

    /// Sends `intent` from `place` (an element's id on the page); its id if it went. A failure
    /// is said at that place ([`Self::error_at`]).
    pub(crate) fn send_at<V: 'static>(
        &mut self,
        place: impl Into<SharedString>,
        session: &Entity<Session>,
        intent: Intent,
        cx: &mut Context<V>,
    ) -> Option<CommandId> {
        self.send_from(Some(place.into()), session, intent, cx)
    }

    fn send_from<V: 'static>(
        &mut self,
        place: Option<SharedString>,
        session: &Entity<Session>,
        intent: Intent,
        cx: &mut Context<V>,
    ) -> Option<CommandId> {
        let outcome = session.update(cx, |s, cx| s.handle(intent, cx));
        cx.notify();
        match outcome {
            Outcome::Sent(id) => {
                self.failure = None;
                self.at = None;
                self.sent.push((id, place));
                Some(id)
            }
            Outcome::Refused(why) => {
                self.failure = Some(why.message().to_owned().into());
                self.at = place;
                None
            }
            _ => None,
        }
    }

    /// Sends `intent` from a dialog: its id, or why it didn't go (said in the dialog).
    pub(crate) fn send_from_dialog<V: 'static>(
        &mut self,
        session: &Entity<Session>,
        intent: Intent,
        cx: &mut Context<V>,
    ) -> Result<CommandId, SharedString> {
        let id = self.send(session, intent, cx);
        let failure = self.failure.take();
        id.ok_or_else(|| failure.unwrap_or_else(|| w::NOT_ALLOWED.into()))
    }

    /// `event`, if it answers one of ours: its failure kept, at the place it was sent from.
    /// The command's id and whether it worked, if it was ours.
    pub(crate) fn heard(&mut self, event: &SessionEvent) -> Option<(CommandId, bool)> {
        let SessionEvent::Reply(id, result) = event else {
            return None;
        };
        let at = self.sent.iter().position(|(s, _)| s == id)?;
        let (_, place) = self.sent.remove(at);
        if let Err(e) = result {
            self.failure = Some(e.message().to_owned().into());
            self.at = place;
        }
        Some((*id, result.is_ok()))
    }

    /// A failure not tied to a place, as an error line at the top of the page.
    pub(crate) fn error(&self, id: &'static str) -> Option<AnyElement> {
        self.failure
            .clone()
            .filter(|_| self.at.is_none())
            .map(|why| inline_error(id, why).into_any_element())
    }

    /// The failure of a change sent from `place`, as an error line to put beside it.
    pub(crate) fn error_at(&self, place: &str, id: impl Into<ElementId>) -> Option<AnyElement> {
        self.failure
            .clone()
            .filter(|_| self.at.as_deref() == Some(place))
            .map(|why| inline_error(id, why).into_any_element())
    }
}

/// Puts `text` in `field`, after the frame (a page fills its fields as it draws, and nothing
/// may change while it does).
pub(crate) fn fill(field: &Entity<TextField>, text: &str, cx: &mut App) {
    let editor = field.read(cx).editor().clone();
    let text = text.to_owned();
    cx.defer(move |cx| {
        editor.update(cx, |e, cx| {
            e.update_editor(cx, |e| {
                e.clear();
                e.insert_text(&text);
            });
        });
    });
}

/// Disables `field` (`locked`) or enables it, as a locked setting row needs; after the frame,
/// like [`fill`]. Whether it is disabled now (what the row may say this frame).
pub(crate) fn lock(field: &Entity<TextField>, locked: bool, cx: &mut App) -> bool {
    let editor = field.read(cx).editor().clone();
    let now = editor.read(cx).is_disabled();
    if now != locked {
        cx.defer(move |cx| editor.update(cx, |e, cx| e.set_disabled(locked, cx)));
    }
    now
}

/// What is in `field`.
pub(crate) fn typed(field: &Entity<TextField>, cx: &App) -> String {
    field.read(cx).editor().read(cx).editor().plain_text()
}

/// Sends `intent` (a fetch, whose answer the stores keep).
pub(crate) fn ask<V: 'static>(
    session: &Entity<Session>,
    intent: Intent,
    cx: &mut Context<V>,
) -> Outcome {
    session.update(cx, |s, cx| s.handle(intent, cx))
}
