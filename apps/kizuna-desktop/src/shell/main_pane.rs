//! The main pane's content. An open channel or DM shows its messages (S4: the channel screen, a
//! cached region of its own); Direct messages, the DM list (S8, a cached region too); the Inbox,
//! its notifications (S10, cached the same way, opening a notification where it happened);
//! "Create a workspace", its page (S12, cached the same way, opening what it makes or joins). Any
//! other place: who is signed in (or that this is the sample) over a line saying messages open
//! here when a channel is open, or, for a place whose screen isn't built, what it will do
//! (docs/04 §9.8); Sign out is the presence picker's (and the macOS app menu's). Over either: a note said once ("This device
//! couldn't keep you signed in…") and a change the server refused (the appearance menu's, as
//! C17 says: Retry once any wait the server named is over, counting down until then; "Sign in"
//! when the server took no session for it).
//!
//! A message's author name opens their profile popover (S11: the channel screen asks, the
//! people host opens it).
//!
//! It redraws when the place or the account changes, never for the connection.

use std::rc::Rc;

use gpui::{
    AnyView, ClickEvent, Context, Entity, EventEmitter, FocusHandle, StyleRefinement, Subscription,
};
use kizuna_feature_dms::{DmListScreen, DmsEvent};
use kizuna_feature_inbox::{InboxEvent, InboxScreen};
use kizuna_feature_messaging::{ChannelEvent, ChannelScreen};
use kizuna_feature_people::PeopleHost;
use kizuna_feature_workspaces::{NewWorkspaceEvent, NewWorkspaceScreen};
use kizuna_session::{ChannelId, Observed, Session, Topic, WorkspaceId, observe_topic, rendered};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::motion::Wake;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::status::callout;

use super::names;
use super::nav::{Nav, Place};
use crate::appearance;
use crate::failure::{self, Actions, OnRetry};
use crate::main_view::MainEvent;

/// What the pane says while no channel is open.
pub const NO_CHANNEL: &str = "Open a channel to read its messages here.";

pub struct MainPane {
    session: Entity<Session>,
    /// Said once, under the headline.
    note: Option<SharedString>,
    place: Option<Place>,
    /// The open channel's (or DM's) messages, and its asks (a profile to open).
    channel: Option<Entity<ChannelScreen>>,
    asks: Option<Subscription>,
    /// Opens the profile popover (S11).
    people: Entity<PeopleHost>,
    /// The DM list, while it shows; where its rows go.
    dms: Option<(Entity<DmListScreen>, Subscription)>,
    /// The Inbox, while it is the place open, and where its notifications open.
    inbox: Option<(Entity<InboxScreen>, Subscription)>,
    /// "Create a workspace" (S12): its page, and what opens the workspace it makes or joins.
    new_workspace: Option<(Entity<NewWorkspaceScreen>, Subscription)>,
    nav: Entity<Nav>,
    retry: FocusHandle,
    /// Redraws while a refused change counts down to Retry.
    tick: Wake,
    _nav: Subscription,
    _account: Observed,
}

impl EventEmitter<MainEvent> for MainPane {}

impl MainPane {
    pub fn new(
        session: Entity<Session>,
        nav: Entity<Nav>,
        people: Entity<PeopleHost>,
        note: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observing = cx.observe_in(&nav, window, |pane: &mut Self, nav, window, cx| {
            let (place, workspace) = {
                let nav = nav.read(cx);
                (nav.place(), nav.workspace())
            };
            if pane.place != place {
                pane.place = place;
                pane.open(place, workspace, window, cx);
                pane.inbox(place == Some(Place::Inbox), cx);
                pane.mount_new_workspace(cx);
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
            nav,
            retry: stop(cx),
            tick: Wake::new(),
            _nav: observing,
            _account: account,
        };
        pane.open(place, workspace, window, cx);
        pane.inbox(place == Some(Place::Inbox), cx);
        pane.mount_new_workspace(cx);
        pane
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
            let opening = cx.subscribe(&screen, move |_, _, event: &InboxEvent, cx| {
                let InboxEvent::Open(target) = *event;
                nav.update(cx, |nav, cx| nav.open_target(target, cx));
            });
            (screen, opening)
        });
    }

    /// "Create a workspace" shows its page while it is the place; what it makes or joins opens.
    fn mount_new_workspace(&mut self, cx: &mut Context<Self>) {
        if self.place != Some(Place::NewWorkspace) {
            self.new_workspace = None;
            return;
        }
        if self.new_workspace.is_some() {
            return;
        }
        let session = self.session.clone();
        let screen = cx.new(|cx| NewWorkspaceScreen::new(session, cx));
        let opened = cx.subscribe(&screen, |pane, _, event: &NewWorkspaceEvent, cx| {
            let NewWorkspaceEvent::Opened(workspace) = *event;
            pane.nav
                .update(cx, |nav, cx| nav.open_workspace(workspace, cx));
        });
        self.new_workspace = Some((screen, opened));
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
        let channel = channel_of(place);
        let workspace = workspace.filter(|_| matches!(place, Some(Place::Channel(_))));
        if self.channel.as_ref().map(|s| s.read(cx).channel()) == channel {
            return;
        }
        if let Some(left) = self.channel.take()
            && channel.is_none()
        {
            // Another channel's screen says it is viewed instead.
            left.update(cx, |screen, cx| screen.leave(cx));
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
                },
            )
        });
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
        let list = cx.new(|cx| DmListScreen::new(session, cx));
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
        let refused = appearance::failure(cx)?;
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
        let screen: Option<AnyView> =
            match (&self.channel, &self.dms, &self.inbox, &self.new_workspace) {
                (Some(channel), ..) => Some(channel.clone().into()),
                (None, Some((list, _)), ..) => Some(list.clone().into()),
                (None, None, Some((inbox, _)), _) => Some(inbox.clone().into()),
                (None, None, None, Some((page, _))) => Some(page.clone().into()),
                (None, None, None, None) => None,
            };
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
            return div()
                .id(names::MAIN_CONTENT)
                .debug_selector(|| names::MAIN_CONTENT.into())
                .size_full()
                .flex()
                .flex_col()
                .children(notices)
                .child(a11y::cached(
                    screen,
                    StyleRefinement::default().flex_1().min_h_0().w_full(),
                    window,
                ))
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

/// The channel `place` shows, if it is one (or a DM).
const fn channel_of(place: Option<Place>) -> Option<ChannelId> {
    match place {
        Some(Place::Channel(channel) | Place::Dm(channel)) => Some(channel),
        _ => None,
    }
}
