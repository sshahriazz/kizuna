//! Members (slices 10.1 and 10.4; the sample's `admin.members`): everyone, found by name, a
//! page at a time (Load more); choosing someone shows their roles (a box each: ticking one
//! gives it at once) and Time out (or End timeout), Kick and Ban, each after a dialog. What the
//! person can't do is disabled, saying why.

use std::sync::Arc;

use gpui::{AppContext as _, Context, Entity, FocusHandle, Render, Subscription, Task, Window};
use kizuna_client_core::backend::{PersonId, RoleId, WorkspaceId};
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::admin::members::{Chosen, MembersArgs, MembersModel};
use kizuna_client_view::admin::{Loading, May, Page, words as w};
use kizuna_session::{CommandId, Feed, Intent, Session, rendered};
use kizuna_ui_kit::button::{Button, ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::choice::checkbox;
use kizuna_ui_kit::focus::{Axis, RovingList, keyed_keys};
use kizuna_ui_kit::form::FormField;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{RowRole, list_item};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, inline_error, screen_error, skeleton};
use kizuna_ui_kit::text::muted;

use super::finder::Finder;
use super::form::Asking;
use super::keyed::{Keyed, refocus};
use super::members_ask::Sanction;
use super::{Changes, ask, body, minutes, now};
use crate::Clock;
use crate::names::MEMBERS_VIEW;

/// The members page.
pub(crate) struct MembersPage {
    pub(super) session: Entity<Session>,
    feed: Feed<MembersModel>,
    finder: Finder,
    rows: Entity<RovingList>,
    pub(super) changes: Changes,
    pub(super) asking: Asking,
    pub(super) dialog: Slot<Dialog>,
    /// A kick or ban on its way: the list starts again once it is done.
    pub(super) refresh_after: Option<CommandId>,
    /// The role boxes' tab stops, by role.
    keyed: Keyed<RoleId>,
    /// A change of the chosen member's roles on its way: the boxes wait for it (each sends
    /// the whole set, so a second tick must start from the first one's answer).
    roles_sending: Option<CommandId>,
    /// An End timeout on its way: its button waits for it.
    ending: Option<CommandId>,
    more: FocusHandle,
    retry: FocusHandle,
    timeout: FocusHandle,
    kick: FocusHandle,
    ban: FocusHandle,
    root: FocusHandle,
    _subs: Vec<Subscription>,
    _minutes: Task<()>,
}

fn feed(page: &mut MembersPage) -> &mut Feed<MembersModel> {
    &mut page.feed
}

/// Adds why `may` says no to `b`.
fn with_why(b: Button, may: &May) -> Button {
    match may.why {
        Some(why) if !may.yes => b.reason(why).disabled(true),
        _ => b,
    }
}

impl MembersPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        cx: &mut Context<Self>,
    ) -> Self {
        let finder = Finder::new(workspace, w::FIND_MEMBER, cx);
        let (now_ms, calendar) = now(cx);
        let args = MembersArgs {
            pages: Arc::new(finder.pages.clone()),
            selected: None,
            calendar,
            now_ms,
        };
        let typed = finder.watch(cx, |page: &mut Self, cx| page.find(false, cx));
        let replies = cx.subscribe(&session, |page: &mut Self, _, event, cx| {
            if page.finder.heard(event) {
                page.changed(cx);
            }
            if let Some((id, ok)) = page.changes.heard(event) {
                if page.roles_sending == Some(id) {
                    page.roles_sending = None;
                }
                if page.ending == Some(id) {
                    page.ending = None;
                }
                let failure = page.changes.failure.clone();
                page.asking.answered(id, ok, failure, &page.dialog, cx);
                if page.refresh_after == Some(id) {
                    page.refresh_after = None;
                    if ok {
                        let mut args = page.feed.memo().args().clone();
                        args.selected = None;
                        page.feed.set_args(args, feed, cx);
                        page.find(true, cx);
                    }
                }
                cx.notify();
            }
        });
        let root = cx.focus_handle();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut page = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            finder,
            rows: cx.new(|cx| RovingList::new(Vec::new(), false, cx)),
            changes: Changes::default(),
            asking: Asking::default(),
            dialog: Slot::new(&root),
            refresh_after: None,
            roles_sending: None,
            keyed: Keyed::default(),
            ending: None,
            more: stop(cx),
            retry: stop(cx),
            timeout: stop(cx),
            kick: stop(cx),
            ban: stop(cx),
            root,
            _subs: vec![typed, replies],
            _minutes: minutes(cx, Self::tick),
        };
        // The roles to offer and where the person stands, what they may do.
        for intent in [
            AccessIntent::FetchRoles { workspace },
            AccessIntent::FetchPermissions { workspace },
        ] {
            let _ = ask(&page.session, Intent::Access(intent), cx);
        }
        page.find(true, cx);
        page
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let (now_ms, calendar) = now(cx);
        let mut args = self.feed.memo().args().clone();
        (args.now_ms, args.calendar) = (now_ms, calendar);
        self.feed.set_args(args, feed, cx);
    }

    pub(super) fn workspace(&self) -> WorkspaceId {
        self.feed.model().workspace
    }

    fn find(&mut self, again: bool, cx: &mut Context<Self>) {
        let session = self.session.clone();
        if self.finder.find(&session, again, cx) {
            self.changed(cx);
        }
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let session = self.session.clone();
        self.finder.more(&session, cx);
        self.changed(cx);
    }

    /// The pages changed: the model is built again from them.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        args.pages = Arc::new(self.finder.pages.clone());
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    fn select(&mut self, person: PersonId, cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        args.selected = Some(person);
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    /// Role `role` given (`on`) or taken from the chosen member: the whole set sent, the
    /// others as they are now, each with its end, lapsed ones left out.
    fn toggle_role(&mut self, role: RoleId, on: bool, cx: &mut Context<Self>) {
        let Some(chosen) = self.feed.model().chosen.clone() else {
            return;
        };
        if self.roles_sending.is_some() || !chosen.may_roles.yes {
            return;
        }
        let workspace = self.workspace();
        // The exact time, not the page's minute: a role lapsed by now is refused whole.
        let roles = chosen.roles_with(role, on, Clock::current(cx).now_ms());
        let intent = Intent::Access(AccessIntent::SetMemberRoles {
            workspace,
            person: chosen.person,
            roles,
        });
        self.roles_sending = self.changes.send(&self.session, intent, cx);
    }

    fn end_timeout(&mut self, person: PersonId, cx: &mut Context<Self>) {
        if self.ending.is_some() {
            return;
        }
        let workspace = self.workspace();
        let intent = Intent::Access(AccessIntent::EndTimeout { workspace, person });
        self.ending = self.changes.send(&self.session, intent, cx);
    }

    fn list(
        &mut self,
        model: &MembersModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let labels: Vec<SharedString> = model
            .rows
            .iter()
            .map(|r| r.a11y_label.clone().into())
            .collect();
        self.rows.update(cx, |rows, cx| {
            if rows.labels() != labels.as_slice() {
                rows.set_labels(labels, cx);
            }
            rows.select(model.selected.unwrap_or(0));
            rows.sync(window);
        });
        let items: Vec<AnyElement> = model
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let person = row.person;
                let detail = if row.timeout_line.is_empty() {
                    row.roles_line.clone()
                } else {
                    format!("{} · {}", row.roles_line, row.timeout_line)
                };
                list_item(("member-row", i), row.name.clone())
                    .role(RowRole::Item)
                    .icon(if row.owner { Icon::Shield } else { Icon::User })
                    .detail(detail)
                    .selected(model.selected == Some(i))
                    .accessible_name(row.a11y_label.clone())
                    .focusable(&self.rows.read(cx).handle(i))
                    .on_click(cx.listener(move |p, _, _, cx| p.select(person, cx)))
                    .into_any_element()
            })
            .collect();
        // The field stays as the list loads or fails (it may hold focus, mid-word).
        let list = if model.state == Loading::Loading {
            skeleton("members-loading", w::MEMBERS, SkeletonShape::Rows(6)).into_any_element()
        } else if model.state == Loading::Failed {
            screen_error("members-failed", w::LOADING_FAILED, "")
                .focusable(&self.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.find(true, cx)))
                .into_any_element()
        } else if items.is_empty() {
            empty_state("members-none", Icon::Users, w::NOBODY_FOUND).into_any_element()
        } else {
            keyed_keys(
                div()
                    .id("members-list")
                    .role(Role::ListBox)
                    .aria_label(SharedString::new_static(w::MEMBERS))
                    .flex()
                    .flex_col()
                    .children(items),
                Axis::Vertical,
                &self.rows,
            )
            .into_any_element()
        };
        let more = model.has_more.then(|| {
            button("members-more", w::LOAD_MORE)
                .variant(ButtonStyle::Secondary)
                .focusable(&self.more)
                .on_click(cx.listener(|p, _, _, cx| p.load_more(cx)))
        });
        let more_failed = model.more_failed.then(|| {
            inline_error("members-more-failed", w::LOADING_FAILED)
                .focusable(&self.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.load_more(cx)))
        });
        section("members-list-section", model.title.clone())
            .child(FormField::text("members-find", &self.finder.field))
            .child(panel().child(list))
            .children(more_failed)
            .children(more.map(|m| div().flex().child(m)))
            .into_any_element()
    }

    fn chosen(&mut self, chosen: Option<Chosen>, cx: &mut Context<Self>) -> AnyElement {
        let Some(chosen) = chosen else {
            return panel()
                .child(muted(w::PICK_MEMBER).readable("members-pick"))
                .into_any_element();
        };
        let sending = self.roles_sending.is_some();
        let roles: Vec<AnyElement> = chosen
            .roles
            .iter()
            .enumerate()
            .map(|(i, role)| {
                let (id, me) = (role.id, cx.weak_entity());
                checkbox(("member-role", i), role.name.clone())
                    .toggle_state(role.held)
                    .disabled(role.locked || sending)
                    .focusable(&self.keyed.get(role.id, cx))
                    .on_toggle(move |state, _, cx| {
                        let _ = me.update(cx, |p, cx| {
                            p.toggle_role(id, state == ToggleState::On, cx);
                        });
                    })
                    .into_any_element()
            })
            .collect();
        let why_roles = chosen
            .may_roles
            .why
            .filter(|_| !chosen.may_roles.yes)
            .map(|why| muted(why).readable("member-roles-why"));
        let person = chosen.person;
        let timeout = if chosen.timed_out {
            button("member-end-timeout", w::END_TIMEOUT)
                .icon(Icon::Clock)
                .variant(ButtonStyle::Secondary)
                .focusable(&self.timeout)
                .disabled(self.ending.is_some())
                .on_click(cx.listener(move |p, _, _, cx| p.end_timeout(person, cx)))
        } else {
            let c = chosen.clone();
            button("member-timeout", w::TIME_OUT)
                .icon(Icon::Clock)
                .variant(ButtonStyle::Secondary)
                .focusable(&self.timeout)
                .on_click(cx.listener(move |p, _, window, cx| {
                    p.ask(Sanction::Timeout, &c, window, cx);
                }))
        };
        let (k, b) = (chosen.clone(), chosen.clone());
        let kick = button("member-kick", w::KICK)
            .icon(Icon::UserX)
            .variant(ButtonStyle::Danger)
            .focusable(&self.kick)
            .on_click(cx.listener(move |p, _, window, cx| p.ask(Sanction::Kick, &k, window, cx)));
        let ban = button("member-ban", w::BAN)
            .icon(Icon::Ban)
            .variant(ButtonStyle::Danger)
            .focusable(&self.ban)
            .on_click(cx.listener(move |p, _, window, cx| p.ask(Sanction::Ban, &b, window, cx)));
        section("member-chosen", chosen.roles_title.clone())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(cx.theme().space.s2)
                    .children(roles)
                    .children(why_roles),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(cx.theme().space.s2)
                    .child(with_why(timeout, &chosen.may_timeout))
                    .child(with_why(kick, &chosen.may_kick))
                    .child(with_why(ban, &chosen.may_ban)),
            )
            .into_any_element()
    }
}

impl Render for MembersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(MEMBERS_VIEW, cx);
        let model = self.feed.model().clone();
        let roles = model
            .chosen
            .as_ref()
            .map(|c| c.roles.clone())
            .unwrap_or_default();
        if self
            .keyed
            .prune(|id| roles.iter().any(|r| r.id == *id), window)
            .is_some()
        {
            refocus(&self.root, window, cx);
        }
        let list = self.list(&model, window, cx);
        let chosen = self.chosen(model.chosen.clone(), cx);
        let content = div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s6)
            .child(list)
            .child(chosen);
        div()
            .id("admin-members")
            .track_focus(&self.root)
            .size_full()
            .child(
                body(Page::Members)
                    .children(self.changes.error("members-failed-change"))
                    .child(content),
            )
            .children(self.dialog.render())
    }
}
