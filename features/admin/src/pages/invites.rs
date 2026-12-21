//! Invites (slice 4.2; the sample's `admin.invites`; docs/04 §9.4 *Table*): the links that still
//! work, newest first, in the kit's data table (Code, Made by, Uses, Expires, and the row's
//! actions), as tall as its rows up to a panel's height (then it scrolls inside). "Create
//! invite" opens a short form (Expires after, Max uses; `invites_create`) and the new link
//! shows at the top, ready to copy. A row's actions (its dots, Enter, or Shift+F10) open a
//! menu: Copy link, and Revoke invite…, which asks in an alert dialog. With none, the empty
//! state offers Create invite. Without Manage invites the actions go and a line says why.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AppContext as _, Context, Entity, FocusHandle, Render, Subscription, Task, Window};
use kizuna_client_core::backend::{DirectoryReply, Invite, WorkspaceId};
use kizuna_client_view::admin::invites::{InviteRow, InvitesArgs, InvitesModel};
use kizuna_client_view::admin::{Answer, Loading, Page, words as w};
use kizuna_session::{CommandId, Feed, Intent, Outcome, Reply, Session, SessionEvent, rendered};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::form::CopyField;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::Menu;
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, screen_error, skeleton};
use kizuna_ui_kit::table::{Cell, Column, DataTable, TableEvent};
use kizuna_ui_kit::text::muted;

use super::form::{self, Asking, FormSpec, Opening};
use super::{Changes, ask, body, minutes, now};
use crate::names::INVITES_VIEW;

type Rows = Rc<RefCell<Vec<InviteRow>>>;

/// Where a failed create or copy says why (beside the form).
pub(super) const AT_FORM: &str = "invite-form";

/// The invites page.
pub(crate) struct InvitesPage {
    pub(super) session: Entity<Session>,
    pub(super) feed: Feed<InvitesModel>,
    /// The list on its way.
    asked: Option<CommandId>,
    /// What the table draws.
    pub(super) shown: Rows,
    /// The table, and whether it has the actions column.
    pub(super) table: Option<(Entity<DataTable>, bool, Subscription)>,
    pub(super) changes: Changes,
    asking: Asking,
    pub(super) dialog: Slot<Dialog>,
    pub(super) menu: Slot<Menu>,
    /// The Create invite form, while open: its choices, as option indexes.
    pub(super) form: Option<(usize, usize)>,
    /// A create on its way.
    pub(super) making: Option<CommandId>,
    /// The invite just made (its code) and its link, ready to copy.
    pub(super) fresh: Option<(String, Entity<CopyField>)>,
    pub(super) stops: Stops,
    pub(super) root: FocusHandle,
    _replies: Subscription,
    _minutes: Task<()>,
}

/// The page's Tab stops.
pub(super) struct Stops {
    pub(super) create: FocusHandle,
    pub(super) expiry: FocusHandle,
    pub(super) uses: FocusHandle,
    pub(super) cancel: FocusHandle,
    pub(super) confirm: FocusHandle,
    pub(super) retry: FocusHandle,
}

fn feed(page: &mut InvitesPage) -> &mut Feed<InvitesModel> {
    &mut page.feed
}

impl InvitesPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (now_ms, calendar) = now(cx);
        let args = InvitesArgs {
            workspace,
            invites: Answer::Waiting,
            calendar,
            now_ms,
        };
        let replies = cx.subscribe_in(&session, window, |page: &mut Self, _, event, window, cx| {
            if let Some((id, ok)) = page.changes.heard(event) {
                let failure = page.changes.failure.clone();
                page.asking.answered(id, ok, failure, &page.dialog, cx);
                if page.making == Some(id) {
                    page.making = None;
                    if let SessionEvent::Reply(_, Ok(Reply::Directory(DirectoryReply::Invite(i)))) =
                        event
                    {
                        page.made(i, window, cx);
                    }
                }
                if ok {
                    page.fetch(cx);
                }
                cx.notify();
            }
            if let SessionEvent::Reply(id, result) = event
                && page.asked == Some(*id)
            {
                page.asked = None;
                let invites = match result {
                    Ok(Reply::Directory(DirectoryReply::Invites(list))) => {
                        Answer::Got(list.clone())
                    }
                    _ => Answer::<Vec<Invite>>::Failed,
                };
                page.set_invites(invites, cx);
            }
        });
        let root = cx.focus_handle();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut page = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            asked: None,
            shown: Rows::default(),
            table: None,
            changes: Changes::default(),
            asking: Asking::default(),
            dialog: Slot::new(&root),
            menu: Slot::new(&root),
            form: None,
            making: None,
            fresh: None,
            stops: Stops {
                create: stop(cx),
                expiry: stop(cx),
                uses: stop(cx),
                cancel: stop(cx),
                confirm: stop(cx),
                retry: stop(cx),
            },
            root,
            _replies: replies,
            _minutes: minutes(cx, Self::tick),
        };
        page.fetch(cx);
        page
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let (now_ms, calendar) = now(cx);
        let mut args = self.feed.memo().args().clone();
        (args.now_ms, args.calendar) = (now_ms, calendar);
        self.feed.set_args(args, feed, cx);
    }

    fn set_invites(&mut self, invites: Answer<Vec<Invite>>, cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        args.invites = invites;
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        let workspace = self.feed.model().workspace;
        if self.feed.model().state == Loading::Failed {
            self.set_invites(Answer::Waiting, cx);
        }
        self.asked = match ask(&self.session, Intent::FetchInvites { workspace }, cx) {
            Outcome::Sent(id) => Some(id),
            _ => None,
        };
        if self.asked.is_none() {
            self.set_invites(Answer::Failed, cx);
        }
    }

    /// Row `row`'s Revoke: asked first, in an alert dialog.
    pub(super) fn ask_revoke(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let (workspace, Some(code)) = (
            model.workspace,
            self.shown.borrow().get(row).map(|r| r.code.clone()),
        ) else {
            return;
        };
        if !model.may_revoke.yes {
            return;
        }
        let opening = Opening {
            slot: |p: &mut Self| &mut p.dialog,
            asking: |p: &mut Self| &mut p.asking,
            title: w::REVOKE_TITLE.into(),
            confirm: ("invite-revoke", w::REVOKE, ButtonStyle::Danger),
            spec: FormSpec {
                alert: true,
                about: Some(w::REVOKE_BODY.into()),
                ..FormSpec::default()
            },
        };
        let send: form::Send<Self> = Rc::new(move |page, _, cx| {
            let intent = Intent::RevokeInvite {
                workspace,
                code: code.clone(),
            };
            page.changes
                .send_from_dialog(&page.session.clone(), intent, cx)
        });
        form::open(self, opening, send, window, cx);
    }

    /// The table, made again when the actions column comes or goes; its rows set.
    fn table(
        &mut self,
        model: &InvitesModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<DataTable> {
        let actions = model.may_revoke.yes;
        let changed = *self.shown.borrow() != model.rows;
        if changed {
            self.shown.borrow_mut().clone_from(&model.rows);
        }
        if let Some((table, had, _)) = &self.table
            && *had == actions
        {
            let table = table.clone();
            if changed {
                let rows = model.rows.len();
                // After the frame: nothing may change while it draws.
                let later = table.clone();
                cx.defer(move |cx| {
                    later.update(cx, |t, cx| {
                        if t.rows() == rows {
                            t.refresh(cx);
                        } else {
                            t.set_rows(rows, cx);
                        }
                    });
                });
            }
            return table;
        }
        let mut columns = vec![
            Column::new(w::COLUMN_CODE).width(12.0),
            Column::new(w::COLUMN_MADE_BY).grow(),
            Column::new(w::COLUMN_USES).width(6.0).end(),
            Column::new(w::COLUMN_EXPIRES).width(10.0),
        ];
        if actions {
            columns.push(Column::new(w::INVITE_ACTIONS).fixed());
        }
        let shown = Rc::clone(&self.shown);
        let rows = model.rows.len();
        let table = cx.new(|cx| {
            DataTable::new(
                w::INVITES,
                columns,
                rows,
                move |row, column, _, _| {
                    let rows = shown.borrow();
                    let Some(r) = rows.get(row) else {
                        return Cell::text("");
                    };
                    match column {
                        0 => Cell::text(r.shown.clone()),
                        1 => Cell::text(r.made_by.clone()),
                        2 => Cell::number(r.uses.clone()),
                        3 => Cell::text(r.expires.clone()),
                        _ => Cell::actions(format!("{} {}", w::INVITE_ACTIONS, r.shown)),
                    }
                },
                cx,
            )
        });
        let heard = cx.subscribe_in(
            &table,
            window,
            |page: &mut Self, _, event: &TableEvent, window, cx| {
                if let TableEvent::Actions { row } = *event {
                    page.open_row_menu(row, window, cx);
                }
            },
        );
        self.table = Some((table.clone(), actions, heard));
        table
    }

    /// The list: the table as tall as its rows, up to a panel's height.
    fn list(
        &mut self,
        model: &InvitesModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let table = self.table(model, window, cx);
        let why = model
            .may_revoke
            .why
            .filter(|_| !model.may_revoke.yes)
            .map(|why| muted(why).readable("invites-why"));
        let cap = cx.theme().layout.panel;
        let height = table.read(cx).content_height(cx).min(cap);
        section("invites-list", model.title.clone())
            .children(why)
            .child(
                div()
                    .debug_selector(|| "invites-table".into())
                    .h(height)
                    .child(table),
            )
            .into_any_element()
    }
}

impl Render for InvitesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(INVITES_VIEW, cx);
        let model = self.feed.model().clone();
        let content = match model.state {
            Loading::Loading => {
                skeleton("invites-loading", w::INVITES, SkeletonShape::Rows(3)).into_any_element()
            }
            Loading::Failed => screen_error("invites-failed", w::LOADING_FAILED, "")
                .focusable(&self.stops.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                .into_any_element(),
            Loading::Ready if model.rows.is_empty() && self.form.is_none() => {
                let mut none = empty_state("invites-none", Icon::Link, w::NO_INVITES)
                    .sentence(w::NO_INVITES_ABOUT);
                if model.may_revoke.yes {
                    none = none.action(self.create_button(&model, cx));
                }
                none.into_any_element()
            }
            Loading::Ready if model.rows.is_empty() => div().into_any_element(),
            Loading::Ready => self.list(&model, window, cx),
        };
        let ready = model.state == Loading::Ready;
        let top = (ready && !model.rows.is_empty() && self.form.is_none())
            .then(|| div().flex().child(self.create_button(&model, cx)));
        let form = ready.then(|| self.form_panel(cx)).flatten();
        let fresh = self.fresh_panel(cx);
        div()
            .id("admin-invites")
            .track_focus(&self.root)
            .size_full()
            .child(
                body(Page::Invites)
                    .children(self.changes.error("invites-failed-change"))
                    .children(top)
                    .children(form)
                    .children(fresh)
                    .child(content),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
