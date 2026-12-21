//! The main pane's content. An open channel or DM shows its messages (S4: the channel screen, a
//! cached region of its own); Direct messages, the DM list (S8, a cached region too); the Inbox,
//! its notifications (S10, cached the same way, opening a notification where it happened);
//! "Create a workspace", its page (S12, cached the same way, opening what it makes or joins);
//! Threads, the threads inbox (S9, cached the same way); a forum, its grid of posts (S16, cached
//! the same way); Browse channels and Saved, theirs (S14, cached the same way; what they open,
//! the shell opens); Discover, public communities to join (S18, cached the same way, opening one
//! joined). A thread summary pressed in a channel, a threads inbox card, a forum's
//! post, or an Inbox notification in a thread asks the shell to show the thread in the right
//! panel, and a forum's New post to start one there ([`PaneEvent`]). Any other place: who is signed in (or that this is the sample) over a line saying messages open
//! here when a channel is open, or, for a place whose screen isn't built, what it will do
//! (docs/04 §9.8); Sign out is the presence picker's (and the macOS app menu's). Over either: a note said once ("This device
//! couldn't keep you signed in…") and a change the server refused (a preference's, as
//! C17 says: Retry once any wait the server named is over, counting down until then; "Sign in"
//! when the server took no session for it).
//!
//! A message's author name opens their profile popover (S11: the channel screen asks, the
//! people host opens it).
//!
//! A jump to a message (S15: a search result opened) waits for its channel's screen, then hands
//! the message to it: the screen shows it in context and marks it (`MainPane::jump`, in
//! [`super::search`]).
//!
//! It redraws when the place or the account changes, never for the connection.

use std::rc::Rc;

use gpui::{
    AnyView, ClickEvent, Context, Entity, EventEmitter, FocusHandle, StyleRefinement, Subscription,
};
use kizuna_client_view::inbox::Target;
use kizuna_feature_channels::{BrowseScreen, ChannelDialogs, ChannelsEvent, SavedScreen};
use kizuna_feature_dms::{DmListScreen, DmsEvent};
use kizuna_feature_forum::ForumScreen;
use kizuna_feature_inbox::{InboxEvent, InboxScreen};
use kizuna_feature_messaging::{ChannelEvent, ChannelScreen};
use kizuna_feature_people::PeopleHost;
use kizuna_feature_settings::appearance;
use kizuna_feature_threads::{ThreadRef, ThreadsEvent, ThreadsScreen};
use kizuna_feature_workspaces::NewWorkspaceScreen;
use kizuna_session::{
    ChannelId, MessageId, Observed, Session, Topic, WorkspaceId, observe_topic, rendered,
};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::motion::Wake;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::status::callout;

use super::message_asks::MessageAsk;
use super::names;
use super::nav::{Nav, Place};
use crate::failure::{self, Actions, Failure, OnRetry};
use crate::main_view::MainEvent;

/// What the pane says while no channel is open.
pub const NO_CHANNEL: &str = "Open a channel to read its messages here.";

/// What the pane asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneEvent {
    /// Show this thread in the right panel (S9; a forum post's, S16).
    OpenThread(ThreadRef),
    /// The channel browser or Saved opens something (S14).
    Channels(ChannelsEvent),
    /// Start a post in this forum, in the right panel (S16).
    NewPost {
        forum: ChannelId,
        workspace: Option<WorkspaceId>,
    },
    /// The open channel's list asks the composer (reply, edit, back to it).
    Message(super::message_asks::MessageAsk),
}

pub struct MainPane {
    pub(super) session: Entity<Session>,
    /// Said once, under the headline.
    note: Option<SharedString>,
    pub(super) place: Option<Place>,
    /// The open channel's (or DM's) messages, and its asks (a profile to open).
    channel: Option<Entity<ChannelScreen>>,
    asks: Option<Subscription>,
    /// Opens the profile popover (S11).
    people: Entity<PeopleHost>,
    /// The DM list, while it shows; where its rows go.
    dms: Option<(Entity<DmListScreen>, Subscription)>,
    /// The Inbox, while it is the place open, and where its notifications open.
    inbox: Option<(Entity<InboxScreen>, Subscription)>,
    /// "Create a workspace" (S12): its page, and what opens the workspace it makes or joins
    /// ([`super::joining`]).
    pub(super) new_workspace: Option<(Entity<NewWorkspaceScreen>, Subscription)>,
    /// The threads inbox (S9), while Threads is the place, and where its cards open.
    threads: Option<(Entity<ThreadsScreen>, Subscription)>,
    /// Browse channels or Saved (S14), while one is the place (with the workspace it browses).
    channel_screen: Option<(Place, Option<WorkspaceId>, AnyView, Subscription)>,
    /// The channel dialogs, the browser's.
    dialogs: Entity<ChannelDialogs>,
    /// A message to show once its channel's screen is up (S15, [`super::search`]).
    pub(super) jump: Option<(ChannelId, MessageId)>,
    /// The open forum's grid (S16), in place of a channel's messages, and where its posts open
    /// ([`super::forum`]).
    pub(super) forum: Option<(Entity<ForumScreen>, Subscription)>,
    /// Discover (S18), while it is the place, and what opens a community.
    pub(super) discover: Option<(Entity<kizuna_feature_admin::DiscoverScreen>, Subscription)>,
    pub(super) nav: Entity<Nav>,
    retry: FocusHandle,
    /// Redraws while a refused change counts down to Retry.
    tick: Wake,
    _nav: Subscription,
    _account: Observed,
}

impl EventEmitter<MainEvent> for MainPane {}
impl EventEmitter<PaneEvent> for MainPane {}

impl MainPane {
    pub fn new(
        session: Entity<Session>,
        nav: Entity<Nav>,
        people: Entity<PeopleHost>,
        dialogs: Entity<ChannelDialogs>,
        note: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observing = cx.observe_in(&nav, window, |pane: &mut Self, nav, window, cx| {
            let (place, workspace, forum) = {
                let nav = nav.read(cx);
                (nav.place(), nav.workspace(), nav.forum())
            };
            if pane.place != place || pane.forum(cx) != forum {
                pane.place = place;
                pane.open(place, workspace, window, cx);
                pane.inbox(place == Some(Place::Inbox), cx);
                pane.mount_new_workspace(cx);
                pane.mount_threads(workspace, cx);
                pane.mount_discover(cx);
                cx.notify();
            }
            if pane.mount_channels(workspace, cx) {
                cx.notify();
            }
        });
        let account = observe_topic(&session, Topic::Account, cx, |_: &mut Self, _, cx| {
            cx.notify();
        });
        let (place, workspace) = {
            let nav = nav.read(cx);
            (nav.place(), nav.workspace())
        };
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut pane = Self {
            session,
            note,
            place,
            channel: None,
            asks: None,
            people,
            dms: None,
            inbox: None,
            new_workspace: None,
            threads: None,
            channel_screen: None,
            dialogs,
            jump: None,
            forum: None,
            discover: None,
            nav,
            retry: stop(cx),
            tick: Wake::new(),
            _nav: observing,
            _account: account,
        };
        pane.open(place, workspace, window, cx);
        pane.inbox(place == Some(Place::Inbox), cx);
        pane.mount_new_workspace(cx);
        pane.mount_threads(workspace, cx);
        pane.mount_channels(workspace, cx);
        pane.mount_discover(cx);
        pane
    }

    /// Browse channels (in `workspace`) and Saved show their screens while they are the place;
    /// true when what shows changed.
    fn mount_channels(&mut self, workspace: Option<WorkspaceId>, cx: &mut Context<Self>) -> bool {
        let wanted = match (self.place, workspace) {
            (Some(Place::BrowseChannels), Some(w)) => Some((Place::BrowseChannels, Some(w))),
            (Some(Place::Saved), _) => Some((Place::Saved, None)),
            _ => None,
        };
        let shown = self.channel_screen.as_ref().map(|(p, w, ..)| (*p, *w));
        if shown == wanted {
            return false;
        }
        let session = self.session.clone();
        self.channel_screen = wanted.map(|(place, workspace)| {
            let (view, opening): (AnyView, _) = match workspace {
                Some(w) => {
                    let dialogs = self.dialogs.clone();
                    let screen = cx.new(|cx| BrowseScreen::new(session, dialogs, w, cx));
                    let opening = cx.subscribe(&screen, forward);
                    (screen.into(), opening)
                }
                None => {
                    let screen = cx.new(|cx| SavedScreen::new(session, cx));
                    let opening = cx.subscribe(&screen, forward);
                    (screen.into(), opening)
                }
            };
            (place, workspace, view, opening)
        });
        true
    }

    /// The open channel's (or DM's) screen.
    pub const fn channel(&self) -> Option<&Entity<ChannelScreen>> {
        self.channel.as_ref()
    }

    /// Shows the Inbox (`shown`) or lets it go.
    fn inbox(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown == self.inbox.is_some() {
            return;
        }
        self.inbox = shown.then(|| {
            let session = self.session.clone();
            let screen = cx.new(|cx| InboxScreen::new(session, cx));
            let nav = self.nav.clone();
            let opening = cx.subscribe(&screen, move |pane, _, event: &InboxEvent, cx| {
                let InboxEvent::Open(target) = *event;
                nav.update(cx, |nav, cx| nav.open_target(target, cx));
                // In a thread: the thread too, in the right panel (S9).
                if let Some(thread) = thread_of(target, &pane.session, cx) {
                    cx.emit(PaneEvent::OpenThread(thread));
                }
            });
            (screen, opening)
        });
    }

    /// Threads shows the threads inbox (of `workspace`) while it is the place; a card pressed
    /// opens its thread in the right panel.
    fn mount_threads(&mut self, workspace: Option<WorkspaceId>, cx: &mut Context<Self>) {
        if self.place != Some(Place::Threads) {
            self.threads = None;
            return;
        }
        if self.threads.is_some() {
            return;
        }
        let session = self.session.clone();
        let screen = cx.new(|cx| ThreadsScreen::new(session, workspace, cx));
        let opening = cx.subscribe(&screen, |_, _, event: &ThreadsEvent, cx| {
            let ThreadsEvent::Open(thread) = *event;
            cx.emit(PaneEvent::OpenThread(thread));
        });
        self.threads = Some((screen, opening));
    }

    /// Shows `place`: a channel's messages (of `workspace`) or a DM's, the DM list, or none; the
    /// conversation shown before is left.
    fn open(
        &mut self,
        place: Option<Place>,
        workspace: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_dms(place == Some(Place::DirectMessages), cx);
        let workspace = workspace.filter(|_| matches!(place, Some(Place::Channel(_))));
        // A forum shows its grid in place of messages (S16).
        let forum = self.nav.read(cx).forum();
        self.mount_forum(forum, workspace, cx);
        let channel = channel_of(place).filter(|channel| forum != Some(*channel));
        if self.channel.as_ref().map(|s| s.read(cx).channel()) == channel {
            self.land(cx);
            return;
        }
        // A jump waiting for another channel's screen is off once this one shows.
        if self.jump.is_some_and(|(c, _)| Some(c) != channel) {
            self.jump = None;
        }
        if let Some(left) = self.channel.take() {
            // Another channel's screen says it is viewed instead; its jump is off either way.
            left.update(cx, |screen, cx| {
                if channel.is_none() {
                    screen.leave(cx);
                } else {
                    screen.stop_jumping(cx);
                }
            });
        }
        self.channel = channel.map(|channel| {
            let session = self.session.clone();
            cx.new(|cx| ChannelScreen::new(session, channel, workspace, cx))
        });
        self.asks = self.channel.as_ref().map(|screen| {
            cx.subscribe_in(
                screen,
                window,
                move |pane: &mut Self, _, event: &ChannelEvent, window, cx| match *event {
                    ChannelEvent::Profile { person, at } => pane.people.update(cx, |people, cx| {
                        people.open_profile(person, workspace, at, window, cx);
                    }),
                    ChannelEvent::OpenThread(thread) => cx.emit(PaneEvent::OpenThread(thread)),
                    other => {
                        if let Some(ask) = MessageAsk::of(other) {
                            cx.emit(PaneEvent::Message(ask));
                        }
                    }
                },
            )
        });
        self.land(cx);
    }

    /// Shows the DM list (made as it shows), or drops it; a row pressed opens its DM.
    fn show_dms(&mut self, show: bool, cx: &mut Context<Self>) {
        if !show {
            self.dms = None;
            return;
        }
        if self.dms.is_some() {
            return;
        }
        let session = self.session.clone();
        // The messages' clock, so the muted rows and the rest of the app agree on the time.
        let wall: kizuna_feature_dms::WallClock =
            Rc::new(|cx: &gpui::App| kizuna_feature_messaging::Clock::current(cx).now_ms());
        let list = cx.new(|cx| DmListScreen::new(session, wall, cx));
        let opened = cx.subscribe(&list, |pane: &mut Self, _, event: &DmsEvent, cx| {
            let place = match *event {
                DmsEvent::Open(channel) => Place::Dm(channel),
                DmsEvent::All => Place::DirectMessages,
            };
            pane.nav.update(cx, |nav, cx| nav.open(place, cx));
        });
        self.dms = Some((list, opened));
    }

    /// The change the server refused, as C17 says, and a redraw when its countdown moves.
    fn refused(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let refused = appearance::refused(cx).map(|(error, at)| Failure::of(&error, at))?;
        if let Some(at) = refused.next_change(cx.background_executor().now()) {
            self.tick.at(at, window, cx);
        }
        let retry: OnRetry = Rc::new(|_: &ClickEvent, _: &mut Window, cx: &mut App| {
            appearance::retry(cx);
        });
        let sign_in: OnRetry = Rc::new(cx.listener(|_, _: &ClickEvent, _, cx| {
            cx.emit(MainEvent::SignIn);
        }));
        let actions = Actions {
            retry: Some(retry),
            sign_in: Some(sign_in),
        };
        Some(failure::inline(
            "appearance-failure",
            &refused,
            &self.retry,
            actions,
            cx,
        ))
    }

    /// The headline and the line under it.
    fn words(&self, cx: &App) -> (String, &'static str) {
        let signed_in = self
            .session
            .read(cx)
            .account()
            .map(|a| a.principal.display_name.clone());
        let place = self
            .place
            .and_then(|p| p.coming_soon().map(|soon| (p.title(), soon)));
        match (place, signed_in) {
            (Some((title, soon)), _) => (title.to_owned(), soon),
            (None, Some(name)) => (format!("Signed in as {name}"), NO_CHANNEL),
            (None, None) => ("You're using the sample".to_owned(), NO_CHANNEL),
        }
    }
}

impl Render for MainPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::MAIN_VIEW, cx);
        let (title, intro) = self.words(cx);
        // Read out as it appears (it shows once, under the headline).
        let note = self.note.clone().map(|note| {
            let panel = callout("main-note", Tone::Warning, note.clone());
            live(
                div()
                    .id("main-note-live")
                    .role(Role::Status)
                    .aria_label(note)
                    .child(panel),
                Politeness::Polite,
            )
        });
        let refused = self.refused(window, cx);
        let screen: Option<AnyView> = self
            .channel
            .as_ref()
            .map(|channel| channel.clone().into())
            .or_else(|| self.forum.as_ref().map(|(f, _)| f.clone().into()))
            .or_else(|| self.dms.as_ref().map(|(list, _)| list.clone().into()))
            .or_else(|| self.inbox.as_ref().map(|(inbox, _)| inbox.clone().into()))
            .or_else(|| self.new_workspace.as_ref().map(|(p, _)| p.clone().into()))
            .or_else(|| self.threads.as_ref().map(|(t, _)| t.clone().into()))
            .or_else(|| {
                self.channel_screen
                    .as_ref()
                    .map(|(.., view, _)| view.clone())
            })
            .or_else(|| self.discover.as_ref().map(|(d, _)| d.clone().into()));
        if let Some(screen) = screen {
            let space = &cx.theme().space;
            let notices: Vec<AnyElement> = note
                .map(IntoElement::into_any_element)
                .into_iter()
                .chain(refused)
                .collect();
            let notices = (!notices.is_empty()).then(|| {
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(space.s3)
                    .p(space.s4)
                    .children(notices)
            });
            let style = StyleRefinement::default().flex_1().min_h_0().w_full();
            // A channel's messages are thin down to the list, whose rows are cached, so a row's
            // motion redraws that row alone (`shell/row.rs`); every other screen is a cached
            // region.
            let screen = if self.channel.is_some() {
                let mut slot = div();
                slot.style().refine(&style);
                slot.child(screen).into_any_element()
            } else {
                a11y::cached(screen, style, window)
            };
            return div()
                .id(names::MAIN_CONTENT)
                .debug_selector(|| names::MAIN_CONTENT.into())
                .size_full()
                .flex()
                .flex_col()
                .children(notices)
                .child(screen)
                .into_any_element();
        }
        div()
            .id(names::MAIN_CONTENT)
            .debug_selector(|| names::MAIN_CONTENT.into())
            .size_full()
            .child(
                page_body("main-page")
                    .kind(PageKind::Onboarding)
                    // Under the header's level-1 title.
                    .child(headline("main-title", title).level(2).intro(intro))
                    .children(note)
                    .children(refused),
            )
            .into_any_element()
    }
}

/// What the channel browser or Saved opens goes to the shell.
fn forward<E>(_: &mut MainPane, _: Entity<E>, event: &ChannelsEvent, cx: &mut Context<MainPane>) {
    cx.emit(PaneEvent::Channels(*event));
}

/// The channel `place` shows, if it is one (or a DM).
const fn channel_of(place: Option<Place>) -> Option<ChannelId> {
    match place {
        Some(Place::Channel(channel) | Place::Dm(channel)) => Some(channel),
        _ => None,
    }
}

/// The thread `target` is in, if it is in one (an Inbox notification or an OS notification in a
/// thread), as the right panel opens it; its root is the store's, if it knows the thread.
pub(super) fn thread_of(target: Target, session: &Entity<Session>, cx: &App) -> Option<ThreadRef> {
    let Target::Thread {
        workspace,
        parent,
        thread,
    } = target
    else {
        return None;
    };
    let root = session
        .read(cx)
        .engine()
        .threads()
        .get(thread)
        .and_then(|t| t.root);
    Some(ThreadRef {
        thread,
        channel: parent,
        root,
        workspace,
    })
}
