//! A DM's or group's details (G151; docs/04 §9.5 "Right panel"), the details panel's body for
//! one: the person's face with their presence, name, username and status, or the group's name
//! and everyone in it (a press opens their profile); then View full profile, Add people, Pinned
//! messages, Files and, in a group, Rename group and Leave group.
//!
//! What a button does is the host's ([`DetailsEvent`]): the DM dialogs are another feature's.
//! While it shows, its people's profiles and presence are asked for and watched, and their
//! statuses run out on the minute; hidden, nothing is.

use std::time::Duration;

use gpui::{Context, Entity, EventEmitter, FocusHandle, Subscription, Task};
use kizuna_client_core::backend::PersonId;
use kizuna_client_engine::IdentityIntent;
use kizuna_client_view::channels::words::{
    ADD_PEOPLE, DETAILS_LOADING, FILES, LEAVE_GROUP, PEOPLE_IN_IT, RENAME_GROUP, VIEW_PROFILE,
};
use kizuna_client_view::channels::{DmDetailsArgs, DmDetailsModel, DmPerson};
use kizuna_client_view::dms::DmPresence;
use kizuna_session::{ChannelId, Feed, Intent, Session, rendered};
use kizuna_ui_kit::avatar::{AvatarSize, Person, Presence, avatar};
use kizuna_ui_kit::button::{Button, ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::heading::section_heading;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{RowKind, list_item};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::{muted, secondary};

use crate::DetailsEvent;
use crate::clock::Clock;
use crate::names::DM_DETAILS_VIEW;

/// The watcher name of its people.
const WATCH: &str = "dm-details";

/// Its buttons, in order, each a Tab stop.
const BUTTONS: usize = 6;

/// The details of one DM or group.
pub(crate) struct DmDetails {
    session: Entity<Session>,
    feed: Feed<DmDetailsModel>,
    stops: [FocusHandle; BUTTONS],
    /// A group's people.
    rows: RovingList,
    /// The right panel shows it.
    shown: bool,
    /// Whom it watches.
    watched: Vec<PersonId>,
    /// The minute moving on, while it shows.
    minutes: Option<Task<()>>,
    /// Someone came or left: who is watched follows.
    _changed: Subscription,
}

impl EventEmitter<DetailsEvent> for DmDetails {}

fn feed(view: &mut DmDetails) -> &mut Feed<DmDetailsModel> {
    &mut view.feed
}

fn rows_of(view: &mut DmDetails) -> &mut RovingList {
    &mut view.rows
}

/// The kit's presence for a DM's.
const fn presence(presence: DmPresence) -> Presence {
    match presence {
        DmPresence::Online => Presence::Online,
        DmPresence::Idle => Presence::Idle,
        DmPresence::DoNotDisturb => Presence::DoNotDisturb,
        DmPresence::Offline => Presence::Offline,
    }
}

impl DmDetails {
    pub(crate) fn new(
        session: Entity<Session>,
        channel: ChannelId,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = args(channel, cx);
        Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            stops: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            rows: RovingList::new(Vec::new(), false, cx),
            shown: false,
            watched: Vec::new(),
            minutes: None,
            _changed: cx.observe_self(Self::watch),
        }
    }

    /// The model as last built (tests).
    pub(crate) fn model(&self) -> &DmDetailsModel {
        self.feed.model()
    }

    /// Whether the right panel shows it: only then are its people watched.
    pub(crate) fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown == self.shown {
            return;
        }
        self.shown = shown;
        self.minutes = shown.then(|| minutes(cx));
        if shown {
            self.tick(cx);
        }
        self.watch(cx);
    }

    /// Its people now, watched while it shows; their profiles, if not known.
    fn watch(&mut self, cx: &mut Context<Self>) {
        let people: Vec<PersonId> = if self.shown {
            self.feed.model().people.iter().map(|p| p.id).collect()
        } else {
            Vec::new()
        };
        if people == self.watched {
            return;
        }
        self.watched.clone_from(&people);
        self.session.update(cx, |s, cx| {
            if !people.is_empty() {
                let fetch = IdentityIntent::FetchProfiles {
                    people: people.clone(),
                    again: false,
                };
                s.handle(Intent::Identity(fetch), cx);
            }
            let watch = IdentityIntent::WatchPresenceFor {
                watcher: WATCH,
                people,
            };
            s.handle(Intent::Identity(watch), cx);
        });
    }

    /// The model is read at this minute (a status run out).
    fn tick(&mut self, cx: &mut Context<Self>) {
        let args = args(self.feed.model().channel, cx);
        self.feed.set_args(args, feed, cx);
    }

    /// The person in a DM: their face, name, username, and how they are.
    fn person(p: &DmPerson, cx: &App) -> AnyElement {
        let s = cx.theme().space;
        let face = avatar("dm-details-face", &who(p))
            .avatar_size(AvatarSize::S64)
            .presence(presence(p.presence))
            .decorative();
        let mut is = p.presence.word().to_owned();
        if !p.status.is_empty() {
            is = format!("{is} · {}", p.status);
        }
        div()
            .flex()
            .items_center()
            .gap(s.s3)
            .child(face)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(s.s1)
                    .child(section_heading("dm-details-name", p.name.clone()).level(3))
                    .when(!p.username.is_empty(), |d| {
                        d.child(muted(p.username.clone()).readable("dm-details-username"))
                    })
                    .child(secondary(is).readable("dm-details-status")),
            )
            .into_any_element()
    }

    /// A group: its name, how many are in it, and who, one Tab stop.
    fn group(&mut self, m: &DmDetailsModel, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        self.rows.sync(window);
        let keys = m.people.iter().map(|p| p.id.to_string().into()).collect();
        let labels = m.people.iter().map(|p| p.name.clone().into()).collect();
        self.rows.set_keyed(keys, labels, cx);
        let rows: Vec<AnyElement> = m
            .people
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let person = p.id;
                let face = avatar(("dm-details-person-face", i), &who(p))
                    .avatar_size(AvatarSize::Row)
                    .presence(presence(p.presence))
                    .in_row()
                    .decorative();
                let row = list_item(("dm-details-person", i), p.name.clone())
                    .kind(RowKind::Line)
                    .leading(face)
                    .accessible_name(p.a11y_label.clone())
                    .focusable(&self.rows.handle(i))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(DetailsEvent::Profile(person));
                    }));
                let row = if p.status.is_empty() {
                    row
                } else {
                    row.detail(p.status.clone())
                };
                div()
                    .id(("dm-details-line", i))
                    .role(Role::ListItem)
                    .child(row)
                    .into_any_element()
            })
            .collect();
        let list = div()
            .id("dm-details-people")
            .role(Role::List)
            .aria_label(SharedString::new_static(PEOPLE_IN_IT))
            .flex()
            .flex_col()
            .children(rows);
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s2)
            .child(section_heading("dm-details-name", m.title.clone()).level(3))
            .child(secondary(m.count.clone()).readable("dm-details-count"))
            .child(focus::roving(
                list,
                Axis::Vertical,
                rows_of,
                |_, _, _, _| {},
                cx,
            ))
            .into_any_element()
    }

    /// What can be done with it.
    fn buttons(&self, m: &DmDetailsModel, cx: &mut Context<Self>) -> Vec<Button> {
        let mut out: Vec<(&'static str, SharedString, Option<Icon>, DetailsEvent)> = Vec::new();
        if let (false, Some(person)) = (m.group, m.people.first()) {
            let open = DetailsEvent::Profile(person.id);
            out.push((
                "dm-details-profile",
                VIEW_PROFILE.into(),
                Some(Icon::User),
                open,
            ));
        }
        let pins = m.pins_label.clone().into();
        out.push((
            "details-pins-button",
            pins,
            Some(Icon::Pin),
            DetailsEvent::Pins,
        ));
        let files = Some(Icon::File);
        out.push((
            "details-files-button",
            FILES.into(),
            files,
            DetailsEvent::Files,
        ));
        let add = Some(Icon::UserPlus);
        out.push((
            "dm-details-add",
            ADD_PEOPLE.into(),
            add,
            DetailsEvent::AddPeople,
        ));
        if m.group {
            let rename = Some(Icon::Pencil);
            out.push((
                "dm-details-rename",
                RENAME_GROUP.into(),
                rename,
                DetailsEvent::RenameGroup,
            ));
            let leave = Some(Icon::Logout);
            out.push((
                "dm-details-leave",
                LEAVE_GROUP.into(),
                leave,
                DetailsEvent::LeaveGroup,
            ));
        }
        out.into_iter()
            .zip(&self.stops)
            .map(|((id, label, icon, event), stop)| {
                let b = button(id, label)
                    .variant(ButtonStyle::Secondary)
                    .focusable(stop)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(event)));
                match icon {
                    Some(icon) => b.icon(icon),
                    None => b,
                }
            })
            .collect()
    }
}

/// `p` as the kit draws people.
fn who(p: &DmPerson) -> Person {
    Person::new(&p.id.to_string(), p.name.clone())
}

/// `channel`'s details, now.
fn args(channel: ChannelId, cx: &App) -> DmDetailsArgs {
    DmDetailsArgs {
        channel,
        now_ms: Clock::current(cx).now_ms(),
    }
}

/// The minute moves on while it shows.
fn minutes(cx: &mut Context<DmDetails>) -> Task<()> {
    cx.spawn(async move |view, cx| {
        loop {
            let wait = cx.update(|cx| Clock::current(cx).until_next_minute());
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            if view.update(cx, |view, cx| view.tick(cx)).is_err() {
                return;
            }
        }
    })
}

impl Render for DmDetails {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(DM_DETAILS_VIEW, cx);
        let m = self.feed.model().clone();
        let s = cx.theme().space;
        let body = div().flex().flex_col().gap(s.s4).p(s.s4);
        if !m.known {
            return body.child(muted(DETAILS_LOADING).readable("details-loading"));
        }
        let top = match m.people.first() {
            Some(person) if !m.group => Self::person(person, cx),
            _ => self.group(&m, window, cx),
        };
        let buttons = self.buttons(&m, cx);
        body.child(top)
            .child(div().flex().flex_wrap().gap(s.s2).children(buttons))
    }
}
