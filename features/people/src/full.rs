//! The full profile in the right panel (docs/04 §9.5 "Right panel": "the full profile"; §9.7 an
//! avatar at `size-avatar-96`; the sample's profile): "Profile" as the pane's heading with
//! Close; the avatar with presence, the name, title, presence and status; Message (or Set a
//! status… on your own); then the facts (username, local time, time zone, role) and the
//! channels you share ("Your channels" on your own).
//!
//! **Keys.** Tab: Close, Message (or Set a status…); the rest is read.

use std::time::Duration;

use gpui::{
    AnyElement, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window, div,
};
use kizuna_client_core::backend::{ChannelId, PersonId, Reply, WorkspaceId};
use kizuna_client_engine::{ConversationIntent, IdentityIntent};
use kizuna_client_view::people::{Answer, ProfileArgs, ProfileModel, ProfileState, words as w};
use kizuna_session::{
    CommandId, ConversationReply, Feed, Intent, Outcome, Session, SessionEvent, rendered,
};
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, avatar};
use kizuna_ui_kit::badge::tag;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::heading::section_heading;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::shell::{TitleKind, pane_header};
use kizuna_ui_kit::status::{SkeletonShape, inline_error, skeleton};
use kizuna_ui_kit::text::{caption, muted, secondary};

use crate::clock::Clock;
use crate::host::{PeopleEvent, PeopleHost};
use crate::names::PROFILE_VIEW;
use crate::{presence, words};

/// The watcher name of the person shown.
const WATCH: &str = "full-profile";

/// What the full profile asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullProfileEvent {
    /// Close the panel.
    Close,
}

/// The full profile. Make it with `cx.new` and [`FullProfile::new`].
pub struct FullProfile {
    session: Entity<Session>,
    host: Entity<PeopleHost>,
    feed: Feed<ProfileModel>,
    close: FocusHandle,
    primary: FocusHandle,
    /// The roles' and the channels' fetches on their way.
    roles: Option<CommandId>,
    common: Option<CommandId>,
    _replies: Subscription,
    _minutes: Task<()>,
}

impl EventEmitter<FullProfileEvent> for FullProfile {}

fn feed(full: &mut FullProfile) -> &mut Feed<ProfileModel> {
    &mut full.feed
}

impl FullProfile {
    /// `person`'s profile (their roles in `workspace`, if any); `close` is its Close button's
    /// focus (the shell's, where focus lands as the right panel opens).
    pub fn new(
        session: Entity<Session>,
        host: Entity<PeopleHost>,
        person: PersonId,
        workspace: Option<WorkspaceId>,
        close: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = Clock::current(cx);
        fn waiting<T>(asks: bool) -> Answer<T> {
            if asks {
                Answer::Waiting
            } else {
                Answer::Failed
            }
        }
        let args = ProfileArgs {
            person,
            workspace,
            now_ms: clock.minute_ms(),
            calendar: clock.calendar().clone(),
            zone: None,
            roles: waiting(workspace.is_some()),
            common: waiting(workspace.is_some()),
        };
        let replies = cx.subscribe(&session, |full: &mut Self, _, event, cx| {
            if let SessionEvent::Reply(id, result) = event {
                full.replied(*id, result, cx);
            }
        });
        let mut full = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            host,
            close,
            primary: cx.focus_handle().tab_stop(true),
            roles: None,
            common: None,
            _replies: replies,
            _minutes: minutes(cx),
        };
        full.ask(person, workspace, cx);
        full
    }

    /// Whose profile it shows.
    #[must_use]
    pub fn person(&self) -> PersonId {
        self.feed.model().person
    }

    /// The workspace whose roles it shows, if any.
    #[must_use]
    pub fn workspace(&self) -> Option<WorkspaceId> {
        self.feed.memo().args().workspace
    }

    /// Where Tab lands first: Close.
    #[must_use]
    pub fn first_focus(&self) -> &FocusHandle {
        &self.close
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &ProfileModel {
        self.feed.model()
    }

    /// Try again: the profile, as it was asked for.
    fn ask_again(&mut self, cx: &mut Context<Self>) {
        let args = self.feed.memo().args();
        let (person, workspace) = (args.person, args.workspace);
        self.ask(person, workspace, cx);
    }

    /// Asks for the profile again, their roles and the channels you share; watches them.
    fn ask(&mut self, person: PersonId, workspace: Option<WorkspaceId>, cx: &mut Context<Self>) {
        let mut intents = vec![
            Intent::Identity(IdentityIntent::FetchProfiles {
                people: vec![person],
                again: true,
            }),
            Intent::Identity(IdentityIntent::WatchPresenceFor {
                watcher: WATCH,
                people: vec![person],
            }),
        ];
        if let Some(workspace) = workspace {
            intents.push(crate::card::roles_of(person, workspace));
            intents.push(Intent::Conversation(
                ConversationIntent::FetchCommonChannels { workspace, person },
            ));
        }
        let sent: Vec<Outcome> = self.session.update(cx, |s, cx| {
            intents.into_iter().map(|i| s.handle(i, cx)).collect()
        });
        let id = |o: Option<&Outcome>| match o {
            Some(Outcome::Sent(id)) => Some(*id),
            _ => None,
        };
        self.roles = id(sent.get(2));
        self.common = id(sent.get(3));
        let mut args = self.feed.memo().args().clone();
        if workspace.is_some() && self.roles.is_none() {
            args.roles = Answer::Failed;
        }
        if workspace.is_some() && self.common.is_none() {
            args.common = Answer::Failed;
        }
        self.feed.set_args(args, feed, cx);
    }

    /// The server's answer to command `id`: their roles, or the channels you share.
    fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, kizuna_session::BackendError>,
        cx: &mut Context<Self>,
    ) {
        let mut args = self.feed.memo().args().clone();
        if self.roles == Some(id) {
            self.roles = None;
            args.roles = crate::card::roles_in(result, args.person);
        } else if self.common == Some(id) {
            self.common = None;
            args.common = match result {
                Ok(Reply::Conversation(ConversationReply::CommonChannels(ids))) => {
                    Answer::Got(ids.clone())
                }
                _ => Answer::Failed,
            };
        } else {
            return;
        }
        self.feed.set_args(args, feed, cx);
    }

    /// Stops watching the person (the panel closed or shows someone else).
    pub fn leave(&self, cx: &mut gpui::App) {
        self.session.update(cx, |s, cx| {
            s.handle(
                Intent::Identity(IdentityIntent::WatchPresenceFor {
                    watcher: WATCH,
                    people: Vec::new(),
                }),
                cx,
            );
        });
    }

    /// Their zone's offset read once the profile names it.
    fn sync_zone(&mut self, cx: &mut Context<Self>) {
        let (timezone, read, now) = {
            let args = self.feed.memo().args();
            let read = args.zone.as_ref().map(|(name, _)| name.clone());
            (self.feed.model().timezone.clone(), read, args.now_ms)
        };
        if timezone.is_empty() || read.as_deref() == Some(timezone.as_str()) {
            return;
        }
        let offset = Clock::current(cx).offset_in(&timezone, now);
        let mut args = self.feed.memo().args().clone();
        args.zone = Some((timezone, offset));
        self.feed.set_args(args, feed, cx);
    }
}

/// The minute moves on: the local time with it.
fn minutes(cx: &mut Context<FullProfile>) -> Task<()> {
    cx.spawn(async move |full, cx| {
        loop {
            let wait = cx.update(|cx| Clock::current(cx).until(None));
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            let turned = full.update(cx, |full, cx| {
                let mut args = full.feed.memo().args().clone();
                args.now_ms = Clock::current(cx).minute_ms();
                full.feed.set_args(args, feed, cx);
            });
            if turned.is_err() {
                return;
            }
        }
    })
}

impl Render for FullProfile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PROFILE_VIEW, cx);
        self.sync_zone(cx);
        let m = self.feed.model().clone();
        let close = icon_button("profile-close", Icon::X, w::CLOSE_PROFILE)
            .focusable(&self.close)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(FullProfileEvent::Close)));
        let header = pane_header("profile-title", w::PROFILE, 2)
            .kind(TitleKind::Pane)
            .child(close);
        let theme = cx.theme().clone();
        let s = &theme.space;
        let body: AnyElement = match m.state {
            ProfileState::Loading => skeleton(
                "profile-loading",
                w::LOADING_PROFILE,
                SkeletonShape::Rows(4),
            )
            .into_any_element(),
            ProfileState::Denied => secondary(w::PROFILE_DENIED)
                .readable("profile-denied")
                .into_any_element(),
            ProfileState::Failed => inline_error("profile-failed", w::PROFILE_FAILED)
                .on_retry(cx.listener(|full, _: &gpui::ClickEvent, _, cx| full.ask_again(cx)))
                .into_any_element(),
            ProfileState::Ready => self.about(&m, cx),
        };
        div()
            .id("profile")
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div().flex_1().min_h_0().child(
                    scroll_area("profile-scroll").child(div().px(s.s4).py(s.s3).child(body)),
                ),
            )
    }
}

impl FullProfile {
    /// The person, Message, the facts and the channels you share.
    fn about(&self, m: &ProfileModel, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let s = &theme.space;
        let mut who = Person::new(&m.person.to_string(), m.name.clone());
        if m.is_me {
            who = who.you();
        }
        let picture = avatar("profile-avatar", &who)
            .avatar_size(AvatarSize::S96)
            .presence(presence(m.presence))
            .on(Ground::App)
            .decorative();
        let what = [m.title.as_str(), m.pronouns.as_str()]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let mut head = div()
            .flex()
            .flex_col()
            .gap(s.s1)
            .child(picture)
            .child(section_heading("profile-name", m.name.clone()).level(3));
        if !what.is_empty() {
            head = head.child(secondary(what).readable("profile-what"));
        }
        head = head.child(muted(m.presence_word).readable("profile-presence"));
        if !m.status.is_empty() {
            head = head.child(secondary(m.status.clone()).readable("profile-status"));
        }
        let host = self.host.clone();
        let person = m.person;
        let offers = self.host.read(cx).offers();
        let primary = if m.is_me {
            button("profile-set-status", w::SET_A_STATUS)
                .icon(Icon::Smile)
                .focusable(&self.primary)
                .on_click(move |_, window, cx| {
                    host.update(cx, |host, cx| host.edit_status(window, cx));
                })
        } else {
            button("profile-message", w::MESSAGE)
                .variant(ButtonStyle::Primary)
                .focusable(&self.primary)
                .disabled(!offers.message)
                .reason(words::MESSAGE_SOON)
                .on_click(move |_, window, cx| {
                    host.update(cx, |host, cx| {
                        host.ask(PeopleEvent::Message(person), window, cx)
                    });
                })
        };
        let facts = [
            (w::USERNAME, m.username.clone()),
            (w::LOCAL_TIME, m.local_time_fact.clone()),
            (w::TIME_ZONE, m.timezone.clone()),
            (w::ROLE, m.role.clone().unwrap_or_default()),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .enumerate()
        .map(|(i, (name, value))| fact(i, name, value));
        let mut tags = div().flex().gap(s.s1);
        if m.owner {
            tags = tags.child(tag("profile-owner", w::OWNER));
        }
        div()
            .flex()
            .flex_col()
            .gap(s.s4)
            .child(head)
            .child(tags)
            .child(div().child(primary))
            .child(div().flex().flex_col().gap(s.s2).children(facts))
            .child(self.common(m, cx))
            .into_any_element()
    }

    /// The channels you share, or yours on your own profile.
    fn common(&self, m: &ProfileModel, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let s = &theme.space;
        let title = if m.is_me {
            w::YOUR_CHANNELS
        } else {
            w::CHANNELS_IN_COMMON
        };
        let list = match (&m.common, self.feed.memo().args().workspace) {
            (_, None) => vec![
                muted(words::COMMON_NEEDS_WORKSPACE)
                    .readable("profile-common-none")
                    .into_any_element(),
            ],
            (Answer::Waiting, _) => vec![
                skeleton(
                    "profile-common-loading",
                    w::CHANNELS_IN_COMMON,
                    SkeletonShape::Rows(2),
                )
                .into_any_element(),
            ],
            (Answer::Failed, _) => vec![
                muted(w::COMMON_FAILED)
                    .readable("profile-common-failed")
                    .into_any_element(),
            ],
            (Answer::Got(channels), _) if channels.is_empty() => vec![
                muted(w::NO_COMMON)
                    .readable("profile-common-empty")
                    .into_any_element(),
            ],
            (Answer::Got(channels), _) => channels.iter().map(channel).collect(),
        };
        // The sample's: a heading at level 3 over the list it names.
        let list = div()
            .id("profile-common")
            .role(Role::List)
            .aria_label(SharedString::new_static(title))
            .flex()
            .flex_col()
            .gap(s.s1)
            .children(list);
        div()
            .flex()
            .flex_col()
            .gap(s.s1)
            .child(section_heading("profile-common-title", title).level(3))
            .child(list)
            .into_any_element()
    }
}

/// "Username: @mei.chen": one fact, read as one line.
fn fact(i: usize, name: &'static str, value: String) -> AnyElement {
    let spoken: SharedString = format!("{name}: {value}").into();
    div()
        .id(("profile-fact", i))
        .role(Role::Label)
        .aria_label(spoken)
        .flex()
        .flex_col()
        .child(caption(name))
        .child(secondary(value))
        .into_any_element()
}

/// A channel you share: "# design".
fn channel((id, name): &(ChannelId, String)) -> AnyElement {
    let label: SharedString = format!("# {name}").into();
    div()
        .id(SharedString::from(format!("profile-channel-{id}")))
        .role(Role::ListItem)
        .aria_label(label.clone())
        .child(secondary(label))
        .into_any_element()
}
