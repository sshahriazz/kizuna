//! Channel access (slice 10.2; the sample's `admin.channel-access`): a channel chosen, whether
//! it is private, then its list: roles and people with what each may do there (Can see, Can
//! post, Can manage), for good or for a day or a week. A line chosen shows its level and Remove;
//! a role is added from a select, a person through a dialog that finds them. Then who is muted
//! there, Unmute each, and Mute someone (a dialog).
//!
//! Zanzibar's way (ADR 028): a level is a grant to a role or a person, no overwrites.

use gpui::{AppContext as _, Context, Entity, FocusHandle, Render, Subscription, Task, Window};
use kizuna_client_core::backend::{
    AccessLevel, ChannelId, MuteFor, PersonId, Subject, WorkspaceId,
};
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::admin::channel_access::{
    ChannelAccessArgs, ChannelAccessModel, LEVELS, level_label,
};
use kizuna_client_view::admin::{Loading, May, Page, words as w};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::button::{Button, ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::choice::{radio, radio_group};
use kizuna_ui_kit::focus::{Axis, RovingList, keyed_keys};
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{RowRole, list_item};
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, screen_error, skeleton};
use kizuna_ui_kit::text::{secondary, strong};

use super::form::Asking;
use super::keyed::{Keyed, refocus};
use super::{Changes, ask, body, minutes, now};
use crate::clock::Clock;
use crate::names::CHANNEL_ACCESS_VIEW;

/// How long a level lasts: the select's options, and each as ms (`None`: for good).
pub(super) const LENGTHS: [(&str, Option<i64>); 3] = [
    (w::FOR_GOOD, None),
    (w::ONE_DAY, Some(86_400_000)),
    (w::ONE_WEEK, Some(7 * 86_400_000)),
];

/// "Mute for".
pub(super) const MUTES: [(&str, MuteFor); 3] = [
    (w::ONE_HOUR, MuteFor::Hour),
    (w::ONE_DAY, MuteFor::Day),
    (w::ONE_WEEK, MuteFor::Week),
];

/// Where a change to the list says why it failed (under the list and its editor).
const AT_LIST: &str = "access-list-section";

/// The channel access page.
pub(crate) struct ChannelAccessPage {
    pub(super) session: Entity<Session>,
    pub(super) feed: Feed<ChannelAccessModel>,
    pub(super) rows: Entity<RovingList>,
    /// The channel whose list was asked for last.
    pub(super) fetched: Option<ChannelId>,
    /// The role chosen to add, and how long a change lasts.
    pub(super) role_to_add: Option<usize>,
    pub(super) length: usize,
    pub(super) changes: Changes,
    pub(super) asking: Asking,
    pub(super) dialog: Slot<Dialog>,
    pub(super) stops: [FocusHandle; 8],
    /// The mutes' Unmute tab stops, by person.
    pub(super) keyed: Keyed<PersonId>,
    pub(super) root: FocusHandle,
    pub(super) _replies: Subscription,
    pub(super) _minutes: Task<()>,
}

fn feed(page: &mut ChannelAccessPage) -> &mut Feed<ChannelAccessModel> {
    &mut page.feed
}

pub(super) fn with_why(b: Button, may: &May) -> Button {
    match may.why {
        Some(why) if !may.yes => b.reason(why).disabled(true),
        _ => b,
    }
}

impl ChannelAccessPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        cx: &mut Context<Self>,
    ) -> Self {
        let (now_ms, calendar) = now(cx);
        let args = ChannelAccessArgs {
            workspace,
            channel: None,
            selected: None,
            calendar,
            now_ms,
        };
        let replies = cx.subscribe(&session, |page: &mut Self, _, event, cx| {
            if let Some((id, ok)) = page.changes.heard(event) {
                let failure = page.changes.failure.clone();
                page.asking.answered(id, ok, failure, &page.dialog, cx);
                cx.notify();
            }
        });
        let root = cx.focus_handle();
        let page = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            rows: cx.new(|cx| RovingList::new(Vec::new(), false, cx)),
            fetched: None,
            role_to_add: None,
            length: 0,
            changes: Changes::default(),
            asking: Asking::default(),
            dialog: Slot::new(&root),
            stops: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            keyed: Keyed::default(),
            root,
            _replies: replies,
            _minutes: minutes(cx, Self::tick),
        };
        for intent in [
            AccessIntent::FetchRoles { workspace },
            AccessIntent::FetchPermissions { workspace },
        ] {
            let _ = ask(&page.session, Intent::Access(intent), cx);
        }
        page
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let (now_ms, calendar) = now(cx);
        let mut args = self.feed.memo().args().clone();
        (args.now_ms, args.calendar) = (now_ms, calendar);
        self.feed.set_args(args, feed, cx);
    }

    pub(super) fn set_args(
        &mut self,
        change: impl FnOnce(&mut ChannelAccessArgs),
        cx: &mut Context<Self>,
    ) {
        let mut args = self.feed.memo().args().clone();
        change(&mut args);
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    /// The chosen channel's list, asked for.
    fn fetch(&mut self, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let (workspace, Some(channel)) = (model.workspace, model.channel_id()) else {
            return;
        };
        self.fetched = Some(channel);
        let intent = Intent::Access(AccessIntent::FetchChannelAccess { workspace, channel });
        let _ = ask(&self.session, intent, cx);
    }

    fn choose_channel(&mut self, index: usize, cx: &mut Context<Self>) {
        let id = self.feed.model().channels.get(index).map(|c| c.id);
        self.role_to_add = None;
        self.set_args(
            |a| {
                a.channel = id;
                a.selected = None;
            },
            cx,
        );
    }

    /// `who` may do `level` in the channel, for the chosen length.
    fn set_level(&mut self, who: Subject, level: AccessLevel, cx: &mut Context<Self>) {
        let Some(channel) = self.feed.model().channel_id() else {
            return;
        };
        let until_ms = LENGTHS
            .get(self.length)
            .and_then(|(_, ms)| *ms)
            .map(|ms| Clock::current(cx).now_ms() + ms);
        let intent = Intent::Access(AccessIntent::SetChannelAccess {
            channel,
            to: who,
            level,
            until_ms,
        });
        self.changes.send_at(AT_LIST, &self.session, intent, cx);
    }

    fn remove(&mut self, who: Subject, cx: &mut Context<Self>) {
        let Some(channel) = self.feed.model().channel_id() else {
            return;
        };
        let intent = Intent::Access(AccessIntent::RemoveChannelAccess { channel, from: who });
        self.changes.send_at(AT_LIST, &self.session, intent, cx);
        self.set_args(|a| a.selected = None, cx);
    }

    fn add_role(&mut self, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let Some(who) = self
            .role_to_add
            .and_then(|i| model.addable_roles.get(i))
            .map(|a| a.who)
        else {
            return;
        };
        self.role_to_add = None;
        self.set_level(who, AccessLevel::Post, cx);
    }

    fn list(
        &mut self,
        model: &ChannelAccessModel,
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
        if model.rows.is_empty() {
            return empty_state("access-none", Icon::Users, w::NOBODY_LISTED).into_any_element();
        }
        let items: Vec<AnyElement> = model
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let who = row.who;
                list_item(("access-row", i), row.name.clone())
                    .role(RowRole::Item)
                    .icon(if row.kind == w::KIND_ROLE {
                        Icon::Shield
                    } else {
                        Icon::User
                    })
                    .detail(format!(
                        "{} · {} · {}",
                        row.kind, row.level_label, row.until
                    ))
                    .selected(model.selected == Some(i))
                    .accessible_name(row.a11y_label.clone())
                    .focusable(&self.rows.read(cx).handle(i))
                    .on_click(
                        cx.listener(move |p, _, _, cx| p.set_args(|a| a.selected = Some(who), cx)),
                    )
                    .into_any_element()
            })
            .collect();
        keyed_keys(
            div()
                .id("access-list")
                .role(Role::ListBox)
                .aria_label(SharedString::new_static(w::PEOPLE_AND_ROLES))
                .flex()
                .flex_col()
                .children(items),
            Axis::Vertical,
            &self.rows,
        )
        .into_any_element()
    }

    /// The chosen line's level, how long, and Remove; then adding.
    fn editor(&mut self, model: &ChannelAccessModel, cx: &mut Context<Self>) -> AnyElement {
        let locked = !model.may_manage.yes;
        let me = cx.weak_entity();
        let length = select(
            "access-length",
            w::FOR_HOW_LONG,
            LENGTHS.iter().map(|(l, _)| option(*l)),
        )
        .value(Some(self.length))
        .focusable(&self.stops[0])
        .disabled(locked)
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |p, cx| {
                p.length = i;
                cx.notify();
            });
        });
        let chosen = model.selected.and_then(|i| model.rows.get(i)).map(|row| {
            let (who, me) = (row.who, cx.weak_entity());
            let mut levels = radio_group("access-level", w::ACCESS)
                .chosen(LEVELS.iter().position(|l| *l == row.level))
                .disabled(locked)
                .horizontal(true)
                .on_change(move |i, _, cx| {
                    let _ = me.update(cx, |p, cx| p.set_level(who, LEVELS[i], cx));
                });
            for level in LEVELS {
                levels = levels.child(radio(level_label(level)));
            }
            let remove = button("access-remove", w::REMOVE)
                .icon(Icon::Trash)
                .variant(ButtonStyle::Danger)
                .focusable(&self.stops[1])
                .on_click(cx.listener(move |p, _, _, cx| p.remove(who, cx)));
            div()
                .flex()
                .flex_col()
                .gap(cx.theme().space.s2)
                .child(strong(row.name.clone()).readable("access-chosen"))
                .child(levels)
                .child(div().flex().child(with_why(remove, &model.may_manage)))
        });
        let me = cx.weak_entity();
        let roles = select(
            "access-add-role-pick",
            w::ADD_ROLE,
            model.addable_roles.iter().map(|a| option(a.name.clone())),
        )
        .value(self.role_to_add)
        .placeholder(w::ADD_ROLE)
        .focusable(&self.stops[2])
        .disabled(locked || model.addable_roles.is_empty())
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |p, cx| {
                p.role_to_add = Some(i);
                cx.notify();
            });
        });
        let add_role = button("access-add-role", w::ADD_ROLE)
            .icon(Icon::Plus)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.stops[3])
            .disabled(self.role_to_add.is_none())
            .on_click(cx.listener(|p, _, _, cx| p.add_role(cx)));
        let add_person = button("access-add-person", w::ADD_PERSON)
            .icon(Icon::UserPlus)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.stops[4])
            .on_click(cx.listener(|p, _, window, cx| p.ask_person(false, window, cx)));
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s4)
            .child(setting_row("access-length-row", w::FOR_HOW_LONG).control(length))
            .children(chosen)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(cx.theme().space.s2)
                    .child(roles)
                    .child(with_why(add_role, &model.may_manage))
                    .child(with_why(add_person, &model.may_manage)),
            )
            .into_any_element()
    }
}

impl Render for ChannelAccessPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(CHANNEL_ACCESS_VIEW, cx);
        let model = self.feed.model().clone();
        if self
            .keyed
            .prune(|p| model.mutes.iter().any(|m| m.person == *p), window)
            .is_some()
        {
            refocus(&self.root, window, cx);
        }
        if model.channel_id().is_some() && model.channel_id() != self.fetched {
            let me = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = me.update(cx, |p, cx| p.fetch(cx));
            });
        }
        let me = cx.weak_entity();
        let channels = select(
            "access-channel",
            w::CHANNEL,
            model.channels.iter().map(|c| option(c.label.clone())),
        )
        .value(model.channel)
        .focusable(&self.stops[6])
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |p, cx| p.choose_channel(i, cx));
        });
        let head = section("access-channel-section", w::CHANNEL)
            .child(setting_row("access-channel-row", w::CHANNEL).control(channels))
            .child(secondary(model.private_line).readable("access-private"));
        let content: Vec<AnyElement> = if model.channels.is_empty() {
            vec![empty_state("access-no-channels", Icon::Hash, w::NO_CHANNELS).into_any_element()]
        } else {
            match model.state {
                Loading::Loading => vec![
                    head.into_any_element(),
                    skeleton(
                        "access-loading",
                        w::PEOPLE_AND_ROLES,
                        SkeletonShape::Rows(4),
                    )
                    .into_any_element(),
                ],
                Loading::Failed => vec![
                    head.into_any_element(),
                    screen_error(
                        "access-failed",
                        w::LOADING_FAILED,
                        model.error.clone().unwrap_or_default(),
                    )
                    .focusable(&self.stops[7])
                    .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                    .into_any_element(),
                ],
                Loading::Ready => {
                    let list = self.list(&model, window, cx);
                    let editor = self.editor(&model, cx);
                    vec![
                        head.into_any_element(),
                        section(AT_LIST, w::PEOPLE_AND_ROLES)
                            .child(panel().child(list))
                            .child(editor)
                            .children(self.changes.error_at(AT_LIST, "access-list-failed"))
                            .into_any_element(),
                        self.mutes(&model, cx),
                    ]
                }
            }
        };
        div()
            .id("admin-channel-access")
            .track_focus(&self.root)
            .size_full()
            .child(
                body(Page::ChannelAccess)
                    .children(self.changes.error("access-failed-change"))
                    .children(content),
            )
            .children(self.dialog.render())
    }
}
