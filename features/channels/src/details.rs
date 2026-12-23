//! The details panel's body (slice 5.4; the sample's `shell-details`, under the right panel's
//! "Details" header, the host's): the open channel's name, kind and topic, how many are in it
//! and who made it; Members, Pinned messages and Files (the host shows them in the panel); Add
//! people to a private channel, Edit channel and Archive channel (its managers: why not,
//! otherwise); Leave or Hide. A DM's or group's details are [`crate::dm_details`]'s.
//!
//! The details are asked for as a channel opens (reply-only), again on Retry, and once people
//! were added.

use gpui::{Context, Entity, EventEmitter, FocusHandle, Subscription};
use kizuna_client_core::backend::{ChannelDetails, ChannelKind};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::channels::words::{
    ADD_PEOPLE, ARCHIVE, EDIT, FILES, HIDE_CHANNEL, LEAVE_CHANNEL, MEMBERS, NO_CHANNEL,
    SHOW_CHANNEL,
};
use kizuna_client_view::channels::{Choice, DetailsArgs, DetailsModel, DmDetailsModel};
use kizuna_client_view::people::Answer;
use kizuna_session::{
    ChannelId, CommandId, ConversationReply, Feed, Intent, Outcome, PersonId, Reply, Session,
    SessionEvent, WorkspaceId, rendered,
};
use kizuna_ui_kit::button::{Button, ButtonStyle, button};
use kizuna_ui_kit::heading::section_heading;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::{muted, secondary};

use crate::clock::Clock;
use crate::dm_details::DmDetails;
use crate::names::DETAILS_VIEW;
use crate::{ChannelDialogs, ChannelsEvent};

/// What the panel asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailsEvent {
    /// Show the channel's members in the right panel.
    Members,
    /// Show its pinned messages in the right panel.
    Pins,
    /// Show its files in the right panel.
    Files,
    /// Show someone's full profile in the right panel (a DM's).
    Profile(PersonId),
    /// Add people to the open DM or group.
    AddPeople,
    /// Rename the open group.
    RenameGroup,
    /// Leave the open group (asked first).
    LeaveGroup,
}

/// Its buttons: Members, Pinned messages, Files, Edit, Add people, Hide or Show, Leave, Archive.
const STOPS: usize = 8;
const MEMBERS_STOP: usize = 0;
const PINS_STOP: usize = 1;
const FILES_STOP: usize = 2;
const EDIT_STOP: usize = 3;
const ADD_STOP: usize = 4;
const HIDE_STOP: usize = 5;
const LEAVE_STOP: usize = 6;
const ARCHIVE_STOP: usize = 7;

/// What the panel is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum About {
    Nothing,
    Dm(ChannelId),
    Channel(WorkspaceId, ChannelId),
}

/// The details panel's body.
pub struct DetailsPanel {
    session: Entity<Session>,
    dialogs: Entity<ChannelDialogs>,
    about: About,
    feed: Option<Feed<DetailsModel>>,
    /// The open DM's.
    dm: Option<(Entity<DmDetails>, Subscription)>,
    asked: Option<CommandId>,
    /// The right panel shows it: only then are the details asked for.
    shown: bool,
    /// What it shows isn't asked for yet (another channel, or it was hidden).
    stale: bool,
    retry: FocusHandle,
    /// Its buttons' Tab stops, in order (`STOPS`).
    stops: [FocusHandle; STOPS],
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<DetailsEvent> for DetailsPanel {}

fn feed(panel: &mut DetailsPanel) -> &mut Feed<DetailsModel> {
    match &mut panel.feed {
        Some(feed) => feed,
        None => unreachable!("only observed while there is a channel"),
    }
}

impl DetailsPanel {
    pub fn new(
        session: Entity<Session>,
        dialogs: Entity<ChannelDialogs>,
        cx: &mut Context<Self>,
    ) -> Self {
        let replies = cx.subscribe(&session, |p: &mut Self, _, event: &SessionEvent, cx| {
            p.replied(event, cx);
        });
        let added = cx.subscribe(&dialogs, |p: &mut Self, _, event: &ChannelsEvent, cx| {
            if let (ChannelsEvent::PeopleAdded(to), About::Channel(_, open)) = (event, p.about)
                && *to == open
            {
                p.stale = true;
                p.fetch_if_shown(cx);
            }
        });
        Self {
            session,
            dialogs,
            about: About::Nothing,
            feed: None,
            dm: None,
            asked: None,
            shown: false,
            stale: false,
            retry: cx.focus_handle().tab_stop(true),
            stops: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            _subscriptions: [replies, added],
        }
    }

    /// What the main pane shows now: a channel of a workspace, a DM, or neither.
    pub fn show(
        &mut self,
        channel: Option<(WorkspaceId, ChannelId)>,
        dm: Option<ChannelId>,
        cx: &mut Context<Self>,
    ) {
        let about = match (channel, dm) {
            (Some((w, c)), _) => About::Channel(w, c),
            (None, Some(dm)) => About::Dm(dm),
            (None, None) => About::Nothing,
        };
        if about == self.about {
            return;
        }
        self.about = about;
        self.asked = None;
        if let Some((left, _)) = self.dm.take() {
            left.update(cx, |d, cx| d.set_shown(false, cx));
        }
        if let About::Dm(channel) = about {
            let (session, shown) = (self.session.clone(), self.shown);
            let view = cx.new(|cx| DmDetails::new(session, channel, cx));
            view.update(cx, |d, cx| d.set_shown(shown, cx));
            let asks = cx.subscribe(&view, |_, _, event: &DetailsEvent, cx| cx.emit(*event));
            self.dm = Some((view, asks));
        }
        let About::Channel(workspace, channel) = about else {
            self.feed = None;
            cx.notify();
            return;
        };
        let args = DetailsArgs {
            workspace,
            channel,
            details: Answer::Waiting,
            calendar: Clock::current(cx).calendar().clone(),
        };
        match &mut self.feed {
            Some(f) => f.set_args(args, feed, cx),
            None => self.feed = Some(Feed::new(&self.session, args, feed, cx)),
        }
        self.stale = true;
        self.fetch_if_shown(cx);
        cx.notify();
    }

    /// Whether the right panel shows it (the host follows the panel): the details are asked
    /// for as it shows, fresh each time.
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown == self.shown {
            return;
        }
        self.shown = shown;
        if let Some((dm, _)) = &self.dm {
            dm.update(cx, |d, cx| d.set_shown(shown, cx));
        }
        self.stale |= shown;
        self.fetch_if_shown(cx);
    }

    fn fetch_if_shown(&mut self, cx: &mut Context<Self>) {
        if self.shown && self.stale {
            self.stale = false;
            self.fetch(cx);
        }
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> Option<&DetailsModel> {
        self.feed.as_ref().map(Feed::model)
    }

    /// The open DM's model as last built (tests).
    #[must_use]
    pub fn dm_model(&self, cx: &App) -> Option<DmDetailsModel> {
        let (dm, _) = self.dm.as_ref()?;
        Some(dm.read(cx).model().clone())
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        let About::Channel(_, channel) = self.about else {
            return;
        };
        let intent = Intent::Conversation(ConversationIntent::FetchChannelDetails { channel });
        if let Outcome::Sent(id) = self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            self.asked = Some(id);
        }
        // Asked again, what is known stays until the answer.
        let known = self.feed.as_ref().is_some_and(
            |f| matches!(&f.memo().args().details, Answer::Got(d) if d.channel.id == channel),
        );
        if !known {
            self.answer(Answer::Waiting, cx);
        }
    }

    fn answer(&mut self, details: Answer<ChannelDetails>, cx: &mut Context<Self>) {
        if let Some(f) = &mut self.feed {
            let mut args = f.memo().args().clone();
            args.details = details;
            f.set_args(args, feed, cx);
        }
    }

    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        if self.asked != Some(*id) {
            return;
        }
        self.asked = None;
        let answer = match result {
            Ok(Reply::Conversation(ConversationReply::Details(d))) => Answer::Got((**d).clone()),
            _ => Answer::Failed,
        };
        self.answer(answer, cx);
    }

    /// Who is in the channel, as its details last said.
    fn members(&self) -> Vec<PersonId> {
        match self.feed.as_ref().map(|f| &f.memo().args().details) {
            Some(Answer::Got(d)) => d.members.clone(),
            _ => Vec::new(),
        }
    }

    /// The managers' and members' actions.
    fn actions(&self, m: &DetailsModel, w: WorkspaceId) -> Vec<Button> {
        let c = m.channel;
        let dialogs = self.dialogs.clone();
        let choice = |b: Button, choice: Choice| {
            let b = b.disabled(!choice.enabled);
            match choice.reason {
                Some(why) => b.reason(why),
                None => b,
            }
        };
        let mut out = Vec::new();
        let d = dialogs.clone();
        out.push(choice(
            button("details-edit", EDIT)
                .variant(ButtonStyle::Secondary)
                .focusable(&self.stops[EDIT_STOP])
                .icon(Icon::Pencil)
                .on_click(move |_, window, cx| d.update(cx, |d, cx| d.edit(w, c, window, cx))),
            m.edit,
        ));
        if let Some(add) = m.add_people {
            let d = dialogs.clone();
            let already = self.members();
            let reads = m.kind == ChannelKind::Announcement;
            out.push(choice(
                button("details-add-people", ADD_PEOPLE)
                    .variant(ButtonStyle::Secondary)
                    .focusable(&self.stops[ADD_STOP])
                    .icon(Icon::UserPlus)
                    .on_click(move |_, window, cx| {
                        let already = already.clone();
                        d.update(cx, |d, cx| d.add_people((w, c), already, reads, window, cx));
                    }),
                add,
            ));
        }
        if let Some(ship) = m.membership {
            if let Some(hidden) = ship.hidden {
                let d = dialogs.clone();
                let label = if hidden { SHOW_CHANNEL } else { HIDE_CHANNEL };
                out.push(choice(
                    button("details-hide", label)
                        .variant(ButtonStyle::Secondary)
                        .focusable(&self.stops[HIDE_STOP])
                        .icon(if hidden { Icon::Eye } else { Icon::EyeOff })
                        .on_click(move |_, _, cx| d.update(cx, |d, cx| d.hide(c, !hidden, cx))),
                    ship.hide,
                ));
            }
            if let Some(leave) = ship.leave {
                let d = dialogs.clone();
                out.push(choice(
                    button("details-leave", LEAVE_CHANNEL)
                        .variant(ButtonStyle::Secondary)
                        .focusable(&self.stops[LEAVE_STOP])
                        .icon(Icon::Logout)
                        .on_click(move |_, window, cx| {
                            d.update(cx, |d, cx| d.leave(w, c, window, cx));
                        }),
                    leave,
                ));
            }
        }
        let d = dialogs;
        out.push(choice(
            button("details-archive", ARCHIVE)
                .variant(ButtonStyle::Danger)
                .focusable(&self.stops[ARCHIVE_STOP])
                .on_click(move |_, window, cx| d.update(cx, |d, cx| d.archive(w, c, window, cx))),
            m.archive,
        ));
        out
    }
}

/// One fact, read as one line.
fn fact(id: &'static str, words: String) -> AnyElement {
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(SharedString::from(words.clone()))
        .child(secondary(words))
        .into_any_element()
}

impl Render for DetailsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(DETAILS_VIEW, cx);
        let s = cx.theme().space;
        let body = div().flex().flex_col().gap(s.s4).p(s.s4);
        let About::Channel(workspace, _) = self.about else {
            return match &self.dm {
                Some((dm, _)) => div().child(dm.clone()),
                None => body.child(muted(NO_CHANNEL).readable("details-note")),
            };
        };
        let Some(m) = self.model().cloned() else {
            return body;
        };
        let name = m.name.clone().unwrap_or_default();
        let mut facts = vec![
            fact("details-kind", m.kind_line.to_owned()),
            fact("details-topic", m.topic.clone()),
            fact("details-members", m.members.clone()),
        ];
        facts.extend(m.created.clone().map(|c| fact("details-created", c)));
        let note = match (m.note, m.failed) {
            (Some(note), true) => Some(
                inline_error("details-failed", note)
                    .focusable(&self.retry)
                    .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                    .into_any_element(),
            ),
            (Some(note), false) => Some(muted(note).readable("details-loading").into_any_element()),
            (None, _) => None,
        };
        let open = div()
            .flex()
            .flex_wrap()
            .gap(s.s2)
            .child(
                button("details-members-button", MEMBERS)
                    .variant(ButtonStyle::Secondary)
                    .focusable(&self.stops[MEMBERS_STOP])
                    .icon(Icon::Users)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DetailsEvent::Members))),
            )
            .child(
                button("details-pins-button", m.pins_label.clone())
                    .variant(ButtonStyle::Secondary)
                    .focusable(&self.stops[PINS_STOP])
                    .icon(Icon::Pin)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DetailsEvent::Pins))),
            )
            // A forum's files are in its posts.
            .when(m.kind != ChannelKind::Forum, |d| {
                d.child(
                    button("details-files-button", FILES)
                        .variant(ButtonStyle::Secondary)
                        .focusable(&self.stops[FILES_STOP])
                        .icon(Icon::File)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DetailsEvent::Files))),
                )
            });
        let actions = self.actions(&m, workspace);
        body.child(section_heading("details-name", format!("# {name}")).level(3))
            .children(facts)
            .children(note)
            .child(open)
            .child(div().flex().flex_wrap().gap(s.s2).children(actions))
    }
}
