//! The profile popover's content (docs/04 §9.9 "Profile popover"; the sample's profile card): an
//! avatar at `size-avatar-64` with presence; the name in `heading`; the username in `small`
//! `text-muted`; the status in `small`; title and local time in `small` `text-secondary`; then
//! "Message" (Small primary; "Set a status…" on your own) and a `dots` button; "View full
//! profile" as a link. Its role in the workspace and "Owner" show as tags (the sample's).
//!
//! It asks for the profile again as it opens (what they set may have changed), and for their
//! roles in the workspace; their presence is watched while it is open (the host's).

use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Task, WeakEntity, Window, div,
};
use kizuna_client_core::backend::{
    DirectoryReply, MemberQuery, PersonId, Reply, RoleId, WorkspaceId,
};
use kizuna_client_engine::{DirectoryIntent, IdentityIntent};
use kizuna_client_view::people::{Answer, ProfileArgs, ProfileModel, ProfileState, words as w};
use kizuna_session::{CommandId, Feed, Intent, Outcome, Session, SessionEvent, rendered};
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, avatar};
use kizuna_ui_kit::badge::tag;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::heading::section_heading;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::link::link;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, inline_error, skeleton};
use kizuna_ui_kit::text::{muted, secondary};

use crate::clock::Clock;
use crate::host::{Offers, PeopleEvent, PeopleHost};
use crate::names::CARD_VIEW;
use crate::{presence, words};

/// The popover's content. Made by [`PeopleHost::open_profile`].
pub struct ProfileCard {
    session: Entity<Session>,
    host: WeakEntity<PeopleHost>,
    feed: Feed<ProfileModel>,
    offers: Offers,
    /// The first control (Message, or Set a status… on your own).
    primary: FocusHandle,
    more: FocusHandle,
    full: FocusHandle,
    /// Their roles' fetch on its way.
    roles: Option<CommandId>,
    _replies: Subscription,
    _minutes: Task<()>,
}

fn feed(card: &mut ProfileCard) -> &mut Feed<ProfileModel> {
    &mut card.feed
}

impl ProfileCard {
    pub(crate) fn new(
        session: Entity<Session>,
        host: WeakEntity<PeopleHost>,
        person: PersonId,
        workspace: Option<WorkspaceId>,
        offers: Offers,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = Clock::current(cx);
        let args = ProfileArgs {
            person,
            workspace,
            now_ms: clock.minute_ms(),
            calendar: clock.calendar().clone(),
            zone: None,
            roles: if workspace.is_some() {
                Answer::Waiting
            } else {
                Answer::Failed
            },
            common: Answer::Failed,
        };
        let replies = cx.subscribe(&session, |card: &mut Self, _, event, cx| {
            if let SessionEvent::Reply(id, result) = event {
                card.replied(*id, result, cx);
            }
        });
        let mut card = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            host,
            offers,
            primary: cx.focus_handle().tab_stop(true),
            more: cx.focus_handle().tab_stop(true),
            full: cx.focus_handle().tab_stop(true),
            roles: None,
            _replies: replies,
            _minutes: minutes(cx),
        };
        card.ask(person, workspace, cx);
        card
    }

    /// What screen readers call the popover: "Mei Chen's profile".
    #[must_use]
    pub fn label(&self) -> SharedString {
        self.feed.model().label.clone().into()
    }

    /// Where focus goes as it opens.
    #[must_use]
    pub fn first_focus(&self) -> FocusHandle {
        self.primary.clone()
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &ProfileModel {
        self.feed.model()
    }

    /// Asks for the profile again and for their roles in the workspace.
    fn ask(&mut self, person: PersonId, workspace: Option<WorkspaceId>, cx: &mut Context<Self>) {
        let roles = workspace.map(|workspace| roles_of(person, workspace));
        let profile = Intent::Identity(IdentityIntent::FetchProfiles {
            people: vec![person],
            again: true,
        });
        let asked = self.session.update(cx, |s, cx| {
            s.handle(profile, cx);
            roles.map(|roles| s.handle(roles, cx))
        });
        match asked {
            Some(Outcome::Sent(id)) => self.roles = Some(id),
            Some(_) => self.set_roles(Answer::Failed, cx),
            None => {}
        }
    }

    /// The server's answer to command `id`.
    fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, kizuna_session::BackendError>,
        cx: &mut Context<Self>,
    ) {
        if self.roles != Some(id) {
            return;
        }
        self.roles = None;
        let roles = roles_in(result, self.feed.model().person);
        self.set_roles(roles, cx);
    }

    fn set_roles(&mut self, roles: Answer<Vec<RoleId>>, cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        args.roles = roles;
        self.feed.set_args(args, feed, cx);
    }

    /// Their zone's offset read once the profile names it.
    fn sync_zone(&mut self, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let args = self.feed.memo().args();
        let read = args.zone.as_ref().map(|(name, _)| name.as_str());
        if read == Some(model.timezone.as_str()) || model.timezone.is_empty() {
            return;
        }
        let clock = Clock::current(cx);
        let zone = (
            model.timezone.clone(),
            clock.offset_in(&model.timezone, args.now_ms),
        );
        let mut args = args.clone();
        args.zone = Some(zone);
        self.feed.set_args(args, feed, cx);
    }

    /// Asks the host for `event` (the popover closes).
    fn ask_host(&self, event: PeopleEvent, window: &mut Window, cx: &mut App) {
        let _ = self.host.update(cx, |host, cx| host.ask(event, window, cx));
    }
}

impl Render for ProfileCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(CARD_VIEW, cx);
        self.sync_zone(cx);
        let m = self.feed.model().clone();
        let theme = cx.theme().clone();
        let s = &theme.space;
        // Until the profile comes (or when it is denied) Message isn't drawn: the popover's
        // first focus is held by what is shown, so Esc still reaches the popover.
        if m.state == ProfileState::Loading {
            return div()
                .track_focus(&self.primary)
                .w_full()
                .child(skeleton(
                    "card-loading",
                    w::LOADING_PROFILE,
                    SkeletonShape::Rows(3),
                ))
                .into_any_element();
        }
        let you = m.is_me;
        let mut who = Person::new(&m.person.to_string(), m.name.clone());
        if you {
            who = who.you();
        }
        let picture = avatar("card-avatar", &who)
            .avatar_size(AvatarSize::S64)
            .presence(presence(m.presence))
            .on(Ground::Overlay)
            .decorative();
        let mut names = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(s.s0_5)
            .child(section_heading("card-name", m.name.clone()).level(2));
        if !m.handle_line.is_empty() {
            names = names.child(muted(m.handle_line.clone()).readable("card-handle"));
        }
        names = names.child(muted(m.presence_word).readable("card-presence"));
        let head = div()
            .flex()
            .items_center()
            .gap(s.s3)
            .child(picture)
            .child(names);
        let mut body = div().flex().flex_col().gap(s.s1).child(head);
        if m.state == ProfileState::Denied {
            body = body.child(secondary(w::PROFILE_DENIED).readable("card-denied"));
            return body.track_focus(&self.primary).into_any_element();
        }
        if m.state == ProfileState::Failed {
            let retry = cx.listener(|card, _: &gpui::ClickEvent, _, cx| {
                let args = card.feed.memo().args();
                let (person, workspace) = (args.person, args.workspace);
                card.ask(person, workspace, cx);
            });
            body = body.child(
                inline_error("card-failed", w::PROFILE_FAILED)
                    .focusable(&self.primary)
                    .on_retry(retry),
            );
            return body.into_any_element();
        }
        let tags = [m.role.clone(), m.owner.then(|| w::OWNER.to_owned())]
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, label)| tag(("card-tag", i), label));
        body = body.child(div().flex().gap(s.s1).children(tags));
        if !m.status.is_empty() {
            body = body.child(secondary(m.status.clone()).readable("card-status"));
        }
        for (id, line) in [("card-title", &m.title), ("card-time", &m.local_time_line)] {
            if !line.is_empty() {
                body = body.child(secondary(line.clone()).readable(id));
            }
        }
        body.child(self.actions(&m, cx)).into_any_element()
    }
}

impl ProfileCard {
    /// Message (or Set a status… on your own) and the dots menu; then View full profile.
    fn actions(&self, m: &ProfileModel, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let s = &theme.space;
        let me = cx.weak_entity();
        let person = m.person;
        let primary = if m.is_me {
            let me = me.clone();
            button("card-status", w::SET_A_STATUS)
                .variant(ButtonStyle::Primary)
                .size(Size::Small)
                .icon(Icon::Smile)
                .focusable(&self.primary)
                .on_click(move |_, window, cx| {
                    let _ = me.update(cx, |card, cx| {
                        let _ = card
                            .host
                            .update(cx, |host, cx| host.edit_status(window, cx));
                    });
                })
        } else {
            let me = me.clone();
            button("card-message", w::MESSAGE)
                .variant(ButtonStyle::Primary)
                .size(Size::Small)
                .focusable(&self.primary)
                .disabled(!self.offers.message)
                .reason(words::MESSAGE_SOON)
                .on_click(move |_, window, cx| {
                    let _ = me.update(cx, |card, cx| {
                        card.ask_host(PeopleEvent::Message(person), window, cx);
                    });
                })
        };
        let username = m.username.clone();
        let copy = icon_button("card-more", Icon::Copy, w::COPY_USERNAME)
            .focusable(&self.more)
            .disabled(username.is_empty())
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(username.clone()));
            });
        let workspace = self.feed.memo().args().workspace;
        let full = link("card-full", w::VIEW_FULL_PROFILE)
            .focusable(&self.full)
            .on_click(move |_, window, cx| {
                let _ = me.update(cx, |card, cx| {
                    card.ask_host(PeopleEvent::FullProfile { person, workspace }, window, cx);
                });
            });
        div()
            .flex()
            .flex_col()
            .gap(s.s2)
            .pt(s.s2)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.s2)
                    .child(primary)
                    .child(copy),
            )
            .child(div().child(full))
    }
}

/// The minute moves on: the local time with it.
fn minutes(cx: &mut Context<ProfileCard>) -> Task<()> {
    cx.spawn(async move |card, cx| {
        loop {
            let wait = cx.update(|cx| Clock::current(cx).until(None));
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            let turned = card.update(cx, |card, cx| {
                let mut args = card.feed.memo().args().clone();
                args.now_ms = Clock::current(cx).minute_ms();
                card.feed.set_args(args, feed, cx);
            });
            if turned.is_err() {
                return;
            }
        }
    })
}

/// Asks for `person`'s roles in `workspace` (the member list's query for one person).
pub(crate) fn roles_of(person: PersonId, workspace: WorkspaceId) -> Intent {
    Intent::Directory(DirectoryIntent::FetchMembers {
        query: MemberQuery {
            people: vec![person],
            limit: 1,
            ..MemberQuery::everyone(workspace)
        },
    })
}

/// `person`'s roles in the answer to [`roles_of`] (none: not a member).
pub(crate) fn roles_in(
    result: &Result<Reply, kizuna_session::BackendError>,
    person: PersonId,
) -> Answer<Vec<RoleId>> {
    match result {
        Ok(Reply::Directory(DirectoryReply::Members(page))) => Answer::Got(
            page.members
                .iter()
                .find(|m| m.person == person)
                .map(|m| m.roles.clone())
                .unwrap_or_default(),
        ),
        _ => Answer::Failed,
    }
}
