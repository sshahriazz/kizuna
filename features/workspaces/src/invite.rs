//! Invite people (docs/04 §9.9 "Dialogs in v2: invite people (a copy field, a people search,
//! invites by email with `mail`)"; catalog 4.2 and 4.7): a large dialog. First the link to
//! share: the copy field ("Copy" says "Copied"), how long it has left and its uses, "Expires
//! after" and "Max uses", "Create link" or "Create new link", and "Revoke link" (asked first,
//! in place). Then the people search (`invite_people`). Its actions: Cancel and "Send
//! invites".
//!
//! The content is its own view ([`InviteView`]): what the dialog draws, redrawn alone as
//! answers arrive. Its state is the view models' ([`InviteLink`], [`InvitePeople`]). A button
//! pressed that goes as its answer arrives hands focus on: "Create link" to the new link's
//! Copy, Revoke to "Create link".

use gpui::{Context, Entity, EventEmitter, FocusHandle, Subscription};
use kizuna_client_view::workspaces::invite_link::{
    self, Ask, CREATE, EXPIRES_AFTER, InviteLink, KEEP, MAX_USES, REVOKE, expiry_options,
    uses_options,
};
use kizuna_client_view::workspaces::invite_people::{self as people_words, InvitePeople};
use kizuna_session::{Session, SessionEvent, WorkspaceId, WorkspaceKind, rendered};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::form::{CopyField, Debounce, TextField};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::menu::{ListBoxState, option, select};
use kizuna_ui_kit::overlay::{Dialog, DialogSize, Kind, Outcome, Slot, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text;

use crate::head::SidebarHead;
use crate::names::INVITE_VIEW;
use crate::words::{self, CANCEL, INVITE_TITLE};

/// What the dialog hears from its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InviteEvent {
    /// The invites went: the summary (the dialog closes).
    Sent(String),
    /// They didn't: the words show in the dialog.
    NotSent,
}

/// Now, as Unix milliseconds, from the host's clock (the link's time left; the models read
/// no clock).
fn now_ms(cx: &gpui::App) -> i64 {
    crate::Clock::of(cx).now_ms()
}

/// The dialog's content.
pub(crate) struct InviteView {
    pub(crate) session: Entity<Session>,
    pub(crate) link: InviteLink,
    pub(crate) people: InvitePeople,
    server: Option<String>,
    copy: Entity<CopyField>,
    /// The link the copy field shows.
    shown: Option<String>,
    pub(crate) search: Entity<TextField>,
    pub(crate) results: Entity<ListBoxState>,
    /// The pause before a search goes (`delay-search`).
    pub(crate) pause: Debounce,
    pub(crate) focus: Focus,
    pub(crate) chips: Vec<FocusHandle>,
    _subscriptions: Vec<Subscription>,
}

/// The content's Tab stops.
pub(crate) struct Focus {
    pub(crate) expiry: FocusHandle,
    pub(crate) uses: FocusHandle,
    pub(crate) create: FocusHandle,
    pub(crate) revoke: FocusHandle,
    pub(crate) keep: FocusHandle,
    pub(crate) retry: FocusHandle,
    pub(crate) email: FocusHandle,
    pub(crate) people_retry: FocusHandle,
}

impl EventEmitter<InviteEvent> for InviteView {}

impl InviteView {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        kind: WorkspaceKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (me, server) = {
            let s = session.read(cx);
            (s.engine().me(), s.server_url().map(str::to_owned))
        };
        let label = if server.is_some() {
            invite_link::LINK
        } else {
            invite_link::CODE
        };
        let copy = cx.new(|cx| CopyField::new(label, "", cx));
        let search = cx.new(|cx| {
            let field = TextField::filter(people_words::SEARCH, cx);
            field
                .editor()
                .update(cx, |e, cx| e.set_placeholder(people_words::PLACEHOLDER, cx));
            field
        });
        let results = cx.new(|cx| ListBoxState::new(Vec::new(), None, cx));
        let mut subscriptions = vec![cx.subscribe_in(
            &session,
            window,
            |v, _, event: &SessionEvent, window, cx| {
                if let SessionEvent::Reply(id, result) = event {
                    v.answered(*id, result, window, cx);
                }
            },
        )];
        subscriptions.push(crate::invite_people::typing(&search, window, cx));
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let focus = Focus {
            expiry: stop(cx),
            uses: stop(cx),
            create: stop(cx),
            revoke: stop(cx),
            keep: stop(cx),
            retry: stop(cx),
            email: stop(cx),
            people_retry: stop(cx),
        };
        let mut view = Self {
            session,
            link: InviteLink::new(workspace, kind, me),
            people: InvitePeople::new(workspace),
            server,
            copy,
            shown: None,
            search,
            results,
            pause: Debounce::default(),
            focus,
            chips: Vec::new(),
            _subscriptions: subscriptions,
        };
        view.ask(Ask::Fetch, cx);
        view
    }

    /// Asks the server `ask` about the link.
    fn ask(&mut self, ask: Ask, cx: &mut Context<Self>) {
        let Some(intent) = self.link.intent(ask) else {
            return;
        };
        let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
        self.link.sent(ask, &outcome);
        cx.notify();
    }

    /// The server answered command `id`.
    fn answered(
        &mut self,
        id: kizuna_session::CommandId,
        result: &Result<kizuna_session::Reply, kizuna_session::BackendError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = self.link.asked(id);
        if self.link.answered(id, result, now_ms(cx)) {
            let view = self.link.view(self.server.as_deref(), now_ms(cx));
            if view.value != self.shown {
                let text = view.value.clone().unwrap_or_default();
                self.copy.update(cx, |c, cx| c.set_value(&text, cx));
                self.shown.clone_from(&view.value);
            }
            self.hand_on_focus(asked, view.value.is_some(), window, cx);
            cx.notify();
        } else {
            self.people_answered(id, result, cx);
        }
    }

    /// `asked` answered and the link is (`shown`) or isn't there: focus on the button pressed,
    /// which is gone now, moves to what replaced it.
    fn hand_on_focus(
        &self,
        asked: Option<Ask>,
        shown: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match asked {
            Some(Ask::Create) if shown && self.focus.create.is_focused(window) => {
                let copy = self.copy.read(cx).button_focus().clone();
                window.focus(&copy, cx);
            }
            Some(Ask::Revoke)
                if !shown
                    && (self.focus.revoke.is_focused(window)
                        || self.focus.keep.is_focused(window)) =>
            {
                window.focus(&self.focus.create, cx);
            }
            _ => {}
        }
    }

    /// The link's part.
    fn link_part(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = self.link.view(self.server.as_deref(), now_ms(cx));
        let this = cx.weak_entity();
        let expiry = {
            let this = this.clone();
            select(
                "invite-expiry",
                EXPIRES_AFTER,
                expiry_options().into_iter().map(option),
            )
            .value(Some(view.expiry))
            .focusable(&self.focus.expiry)
            .on_change(move |i, _, cx| {
                this.update(cx, |v, cx| {
                    v.link.choose_expiry(i);
                    cx.notify();
                })
                .ok();
            })
        };
        let uses = select(
            "invite-uses",
            MAX_USES,
            uses_options().into_iter().map(option),
        )
        .value(Some(view.uses))
        .focusable(&self.focus.uses)
        .on_change(move |i, _, cx| {
            this.update(cx, |v, cx| {
                v.link.choose_uses(i);
                cx.notify();
            })
            .ok();
        });
        let busy = &view.busy;
        let create = view.create.map(|label| {
            let style = if label == CREATE {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Secondary
            };
            button("invite-create", label)
                .variant(style)
                .focusable(&self.focus.create)
                .loading(busy.contains(&Ask::Create))
                .on_click(cx.listener(|v, _, _, cx| v.ask(Ask::Create, cx)))
                .into_any_element()
        });
        let revoke = if view.confirming {
            vec![
                button("invite-revoke-confirm", REVOKE)
                    .variant(ButtonStyle::Danger)
                    .focusable(&self.focus.revoke)
                    .loading(busy.contains(&Ask::Revoke))
                    .on_click(cx.listener(|v, _, _, cx| v.ask(Ask::Revoke, cx)))
                    .into_any_element(),
                button("invite-revoke-keep", KEEP)
                    .focusable(&self.focus.keep)
                    .on_click(cx.listener(|v, _, window, cx| {
                        v.link.confirm_revoke(false);
                        window.focus(&v.focus.revoke, cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            ]
        } else if view.can_revoke {
            vec![
                button("invite-revoke", REVOKE)
                    .variant(ButtonStyle::Ghost)
                    .focusable(&self.focus.revoke)
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.link.confirm_revoke(true);
                        cx.notify();
                    }))
                    .into_any_element(),
            ]
        } else {
            Vec::new()
        };
        let failure = view.failure.map(|(ask, failure)| {
            let error =
                inline_error("invite-link-failed", failure.text).focusable(&self.focus.retry);
            let error = if failure.retry {
                error.on_retry(cx.listener(move |v, _, _, cx| v.ask(ask, cx)))
            } else {
                error
            };
            error.into_any_element()
        });
        let theme = cx.theme().clone();
        let space = &theme.space;
        section("invite-link", words::LINK_SECTION)
            .children(view.value.map(|_| self.copy.clone()))
            .children(view.detail.map(|d| a11y::text("invite-link-detail", d)))
            .children((!view.status.is_empty()).then(|| {
                div()
                    .id("invite-link-status")
                    .role(Role::Status)
                    .aria_label(view.status.clone())
                    .child(text::secondary(view.status.clone()))
            }))
            .child(div().flex().gap(space.s3).child(expiry).child(uses))
            .child(div().flex().gap(space.s2).children(create).children(revoke))
            .children(failure)
            .into_any_element()
    }
}

impl Render for InviteView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(INVITE_VIEW, cx);
        let link = self.link_part(cx);
        let people = self.people_part(cx);
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s6)
            .child(link)
            .child(people)
    }
}

/// Opens the invite dialog on `content` in `slot`; the dialog.
pub(crate) fn dialog(
    content: &Entity<InviteView>,
    slot: &mut Slot<Dialog>,
    window: &mut Window,
    cx: &mut Context<SidebarHead>,
) -> Entity<Dialog> {
    let (body, press) = (content.clone(), content.downgrade());
    let first = content
        .read(cx)
        .search
        .read(cx)
        .editor()
        .read(cx)
        .focus_handle()
        .clone();
    slot.open(
        Kind::Dialog,
        |head: &mut SidebarHead| &mut head.dialog,
        move |_, cx| {
            Dialog::new(INVITE_TITLE, cx)
                .size(DialogSize::Large)
                .body(move |_, _| body.clone().into_any_element())
                .actions(
                    [
                        dialog_action("invite-cancel", CANCEL).safe(),
                        dialog_action("invite-send", people_words::SEND)
                            .variant(ButtonStyle::Primary)
                            .on_press(move |_, cx| {
                                press
                                    .update(cx, |v, cx| v.send(cx))
                                    .unwrap_or(Outcome::Stay)
                            }),
                    ],
                    cx,
                )
                .focus_first(&first)
        },
        window,
        cx,
    )
}
