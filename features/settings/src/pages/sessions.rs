//! Sessions and devices (slice 3.5; the sample's page; docs/04 §9.4 tall rows): where you're
//! signed in, this device first, each a tall row (`device-desktop` or `device-mobile`, the
//! device, the app and where, when it was last used) with Revoke at its end; "This device"
//! instead of Revoke on yours. Under them, signing out everywhere else. Each sign-out asks
//! first (an alert dialog, focus on Cancel); the row goes at once, and a refusal says why.
//!
//! The owner's limits (90 days without use, a year at most) are said under the list.

use gpui::{Context, Entity, FocusHandle, Render, Task, Window};
use kizuna_client_core::backend::{DeviceSessionId, RevokeTarget};
use kizuna_client_view::settings::{Loading, Page, SessionRow, SessionsArgs, SessionsModel, words};
use kizuna_session::{BackendError, CommandId, Feed, Session, SessionEvent, rendered};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::badge::tag;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{RowKind, RowRole, list_item};
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome, Slot, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, inline_error, screen_error, skeleton};
use kizuna_ui_kit::text::muted;

use super::{body, minutes, now};
use crate::names::SESSIONS_VIEW;

/// The sessions page.
pub(crate) struct SessionsPage {
    session: Entity<Session>,
    feed: Feed<SessionsModel>,
    root: FocusHandle,
    /// Each row's Revoke button, by place in the list.
    revoke: Vec<FocusHandle>,
    others: FocusHandle,
    retry: FocusHandle,
    dialog: Slot<Dialog>,
    /// The sign-out on its way, and what the server said if it refused.
    sent: Option<CommandId>,
    refused: Option<String>,
    _minutes: Task<()>,
    _replies: gpui::Subscription,
}

fn feed(page: &mut SessionsPage) -> &mut Feed<SessionsModel> {
    &mut page.feed
}

impl SessionsPage {
    pub(crate) fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let (now_ms, calendar) = now(cx);
        let feed = Feed::new(&session, SessionsArgs { now_ms, calendar }, feed, cx);
        let replies = cx.subscribe(&session, |page: &mut Self, _, event: &SessionEvent, cx| {
            if let SessionEvent::Reply(id, answer) = event {
                page.answered(*id, answer.as_ref().err(), cx);
            }
        });
        session.update(cx, |s, cx| {
            s.fetch_sessions(cx);
        });
        let root = cx.focus_handle();
        Self {
            dialog: Slot::new(&root),
            root,
            feed,
            revoke: Vec::new(),
            others: cx.focus_handle().tab_stop(true),
            retry: cx.focus_handle().tab_stop(true),
            sent: None,
            refused: None,
            session,
            _minutes: minutes(cx, Self::tick),
            _replies: replies,
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let (now_ms, calendar) = now(cx);
        self.feed
            .set_args(SessionsArgs { now_ms, calendar }, feed, cx);
    }

    /// Signs out `target` (asked already).
    fn revoke(&mut self, target: RevokeTarget, cx: &mut Context<Self>) {
        self.refused = None;
        self.sent = self
            .session
            .update(cx, |s, cx| s.revoke_sessions(target, cx));
        cx.notify();
    }

    /// The server answered: a refused sign-out says why (the row is back on the list).
    fn answered(&mut self, id: CommandId, error: Option<&BackendError>, cx: &mut Context<Self>) {
        if self.sent != Some(id) {
            return;
        }
        self.sent = None;
        self.refused = error.map(|e| e.message().to_owned());
        cx.notify();
    }

    /// Asks before signing out `target`: `title`, `body`, the danger button `confirm`.
    fn ask(
        &mut self,
        target: RevokeTarget,
        (title, body, confirm): (String, String, &'static str),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = cx.weak_entity();
        self.dialog.open(
            Kind::Dialog,
            |p: &mut Self| &mut p.dialog,
            move |_, cx| {
                Dialog::new(title, cx)
                    .alert()
                    .body(move |_, _| a11y::text("revoke-body", body.clone()).into_any_element())
                    .actions(
                        [
                            dialog_action("revoke-cancel", words::CANCEL).safe(),
                            dialog_action("revoke-confirm", confirm)
                                .variant(ButtonStyle::Danger)
                                .on_press(move |_, cx| {
                                    let target = target.clone();
                                    let _ = page.update(cx, |p, cx| p.revoke(target, cx));
                                    Outcome::Close
                                }),
                        ],
                        cx,
                    )
            },
            window,
            cx,
        );
    }

    fn row(&self, index: usize, row: &SessionRow, cx: &mut Context<Self>) -> AnyElement {
        let end = if row.this_device {
            tag(("session-this", index), words::THIS_DEVICE).into_any_element()
        } else {
            let id: DeviceSessionId = row.id;
            let question = (
                words::REVOKE_TITLE.to_owned(),
                row.revoke_body.clone(),
                words::REVOKE_CONFIRM,
            );
            button(("session-revoke", index), words::REVOKE)
                .variant(ButtonStyle::Secondary)
                .accessible_name(row.revoke_label.clone())
                .focusable(&self.revoke[index])
                .on_click(cx.listener(move |p, _, window, cx| {
                    p.ask(RevokeTarget::One(id), question.clone(), window, cx);
                }))
                .into_any_element()
        };
        let mut detail = vec![row.app.clone()];
        if !row.place.is_empty() {
            detail.push(row.place.clone());
        }
        detail.push(row.seen.clone());
        list_item(("session", index), row.device.clone())
            .kind(RowKind::Tall)
            .role(RowRole::Item)
            .icon(if row.mobile {
                Icon::DeviceMobile
            } else {
                Icon::DeviceDesktop
            })
            .detail(detail.join(" · "))
            .accessible_name(row.label.clone())
            .end(end)
            .into_any_element()
    }

    fn list(&mut self, model: &SessionsModel, cx: &mut Context<Self>) -> AnyElement {
        while self.revoke.len() < model.rows.len() {
            self.revoke.push(cx.focus_handle().tab_stop(true));
        }
        let rows: Vec<AnyElement> = model
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| self.row(i, row, cx))
            .collect();
        let list = div()
            .id("sessions-list")
            .role(Role::List)
            .aria_label(SharedString::new_static(words::SESSIONS_LIST))
            .flex()
            .flex_col()
            .children(rows);
        let question = (
            words::SIGN_OUT_OTHERS_TITLE.to_owned(),
            model.others_body.clone(),
            words::SIGN_OUT_OTHERS_CONFIRM,
        );
        let others = button("sessions-others", words::SIGN_OUT_OTHERS)
            .variant(ButtonStyle::Danger)
            .disabled(model.others == 0)
            .focusable(&self.others)
            .on_click(cx.listener(move |p, _, window, cx| {
                p.ask(RevokeTarget::AllOthers, question.clone(), window, cx);
            }));
        let everywhere = section("sessions-everywhere", words::EVERYWHERE_ELSE)
            .about(if model.others == 0 {
                words::NO_OTHER_SESSIONS
            } else {
                words::EVERYWHERE_ELSE_ABOUT
            })
            .child(div().child(others));
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s8)
            .child(
                section("sessions-where", words::WHERE_SIGNED_IN)
                    .child(panel().child(list))
                    .children(
                        self.refused
                            .clone()
                            .map(|why| inline_error("sessions-refused", why)),
                    )
                    .child(muted(words::SESSION_LIMITS).readable("sessions-limits")),
            )
            .child(everywhere)
            .into_any_element()
    }
}

impl Render for SessionsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SESSIONS_VIEW, cx);
        let model = self.feed.model().clone();
        let content = match model.state {
            Loading::Loading => skeleton(
                "sessions-loading",
                words::SESSIONS_LOADING,
                SkeletonShape::Rows(3),
            )
            .into_any_element(),
            Loading::Failed => screen_error(
                "sessions-failed",
                words::SESSIONS_FAILED,
                words::SESSIONS_FAILED_SENTENCE,
            )
            .focusable(&self.retry)
            .on_retry(cx.listener(|p, _, _, cx| {
                p.session.update(cx, |s, cx| {
                    s.fetch_sessions(cx);
                });
            }))
            .into_any_element(),
            Loading::Ready => self.list(&model, cx),
        };
        div()
            .id("settings-sessions")
            .track_focus(&self.root)
            .size_full()
            .child(body(Page::Sessions).child(content))
            .children(self.dialog.render())
    }
}
