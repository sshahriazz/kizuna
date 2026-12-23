//! Both overlays in one place for the host's window: the quick switcher (in its kit panel) and
//! the search overlay (in a large dialog), each in a slot of its own, and where to go once a
//! row or a result is chosen ([`SearchEvent`]).
//!
//! - **A channel joined, or a DM**, goes at once.
//! - **A channel not joined** (a team's, the server found it) is joined first, then goes.
//! - **Someone with no DM listed** goes to the DM with exactly them if the list has it, else the
//!   server makes it (`open_dm`), then it goes.
//! - **A search result** goes to its message in context ([`SearchEvent::Jump`]), in its
//!   channel's workspace: a DM's has none; a channel's is the loaded list's that has it, else
//!   the server's (`fetch_channel_details`), asked for first. A channel the server doesn't
//!   know as a workspace's is a DM's not loaded yet (the DM list loads its first page only).
//!
//! The overlay has closed by the time a join, a DM or a channel's details come back, so a
//! refusal is said politely in the host's own live region (taken away `delay-toast` later,
//! so the same refusal said again is heard again), and the place stays as it was.
//!
//! Opening either overlay asks for what its rows are named from, unless someone has: every
//! workspace's channels and the DM list.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Window, div,
};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::search::{Destination, Jump, words};
use kizuna_session::{
    ChannelId, CommandId, ConversationReply, ErrorCode, Intent, Outcome, PersonId, Reply,
    ServerCode, Session, SessionEvent, WorkspaceId,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::overlay::{Dialog, DialogSize, Kind, QuickSwitcher, Slot};
use kizuna_ui_kit::prelude::App;
use kizuna_ui_kit::press::{Politeness, live};

use crate::search_view::{SearchView, SearchViewEvent};
use crate::switcher_view::{SwitcherEvent, SwitcherView};

/// The workspace open in the host's window (the switcher ranks its channels first and asks
/// about its members).
pub type Here = Rc<dyn Fn(&App) -> Option<WorkspaceId>>;

/// Where the host goes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchEvent {
    /// A channel of `workspace` (joined, or just joined).
    Channel {
        workspace: WorkspaceId,
        channel: ChannelId,
    },
    /// A DM or a group.
    Dm(ChannelId),
    /// A message, in context: its channel (and thread) open, the message shown and marked.
    /// Its `workspace` is resolved: `None` only for a DM's.
    Jump(Jump),
}

/// What the command on its way is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Join(WorkspaceId),
    Dm,
    /// A search result's channel, whose workspace isn't loaded here.
    Where(Jump),
}

/// The quick switcher's and the search overlay's slots. Render it as the host root's child.
pub struct SearchHost {
    session: Entity<Session>,
    here: Here,
    switcher: Slot<QuickSwitcher>,
    search: Slot<Dialog>,
    switcher_view: Option<Entity<SwitcherView>>,
    search_view: Option<Entity<SearchView>>,
    /// The joins, DMs and lookups on their way (each its own).
    asked: Vec<(CommandId, Asked)>,
    /// What the live region says now (a refusal after the overlay closed); empty once heard.
    speaking: SharedString,
    /// What it said last, kept after the region goes (tests).
    said: SharedString,
    /// The region's stay, then it goes.
    quiet: Option<Task<()>>,
    _replies: Subscription,
}

impl EventEmitter<SearchEvent> for SearchHost {}

impl SearchHost {
    /// The overlays on `session`, `here` saying the open workspace; `fallback` takes focus if
    /// what opened one is gone as it closes (the host's main pane).
    pub fn new(
        session: Entity<Session>,
        here: Here,
        fallback: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let replies = cx.subscribe(&session, |host: &mut Self, _, event: &SessionEvent, cx| {
            host.replied(event, cx);
        });
        Self {
            session,
            here,
            switcher: Slot::new(fallback),
            search: Slot::new(fallback),
            switcher_view: None,
            search_view: None,
            asked: Vec::new(),
            speaking: SharedString::default(),
            said: SharedString::default(),
            quiet: None,
            _replies: replies,
        }
    }

    /// The quick switcher's view, while it is open (tests).
    #[must_use]
    pub fn switcher(&self) -> Option<&Entity<SwitcherView>> {
        self.switcher_view
            .as_ref()
            .filter(|_| self.switcher.is_open())
    }

    /// The search overlay's view, while it is open (tests).
    #[must_use]
    pub fn search(&self) -> Option<&Entity<SearchView>> {
        self.search_view.as_ref().filter(|_| self.search.is_open())
    }

    /// What the live region last said (tests).
    #[must_use]
    pub const fn said(&self) -> &SharedString {
        &self.said
    }

    /// Opens the quick switcher (⌘K), the search overlay closing if it was open.
    pub fn open_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.close(window, cx);
        self.want_places(cx);
        let workspace = (self.here)(cx);
        let session = self.session.clone();
        let view = cx.new(|cx| SwitcherView::new(session, workspace, window, cx));
        let first = view.read(cx).field_focus(cx);
        let chose = cx.subscribe_in(
            &view,
            window,
            |host: &mut Self, _, event: &SwitcherEvent, window, cx| {
                let SwitcherEvent::Chose(destination) = *event;
                host.close_switcher(window, cx);
                host.go(destination, cx);
            },
        );
        self.switcher_view = Some(view.clone());
        let (field, body) = (view.clone(), view.clone());
        let panel = self.switcher.open(
            Kind::Dialog,
            |h: &mut Self| &mut h.switcher,
            move |_, cx| {
                QuickSwitcher::new(words::SWITCHER, cx)
                    .field(move |_, cx| SwitcherView::field(&field, cx))
                    .body(move |_, _| body.clone().into_any_element())
                    .focus_first(&first)
            },
            window,
            cx,
        );
        let scroll = panel.read(cx).scroll_handle().clone();
        view.update(cx, |v, _| v.scrolls_in(&scroll));
        self.switcher.keep(chose);
    }

    /// Opens the search overlay (⌘F, the sidebar's field), the switcher closing if it was open.
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.switcher.close(window, cx);
        self.want_places(cx);
        let workspace = (self.here)(cx);
        let session = self.session.clone();
        let view = cx.new(|cx| SearchView::new(session, workspace, window, cx));
        let first = view.read(cx).field_focus(cx);
        let opened = cx.subscribe_in(
            &view,
            window,
            |host: &mut Self, _, event: &SearchViewEvent, window, cx| {
                let SearchViewEvent::Open(jump) = *event;
                host.search.close(window, cx);
                host.jump(jump, cx);
            },
        );
        self.search_view = Some(view.clone());
        let (head, body) = (view.clone(), view.clone());
        let dialog = self.search.open(
            Kind::Dialog,
            |h: &mut Self| &mut h.search,
            move |_, cx| {
                Dialog::new(words::SEARCH, cx)
                    .size(DialogSize::Large)
                    .pinned(move |_, cx| SearchView::head(&head, cx))
                    .body(move |_, _| body.clone().into_any_element())
                    .focus_first(&first)
            },
            window,
            cx,
        );
        let scroll = dialog.read(cx).scroll_handle().clone();
        view.update(cx, |v, _| v.scrolls_in(&scroll));
        self.search.keep(opened);
    }

    /// Choosing closes the switcher at once (the destination is the feedback, row 8).
    fn close_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.switcher.view().cloned() {
            panel.update(cx, |p, cx| p.close_now(cx));
        }
        self.switcher.close(window, cx);
    }

    /// Goes where `destination` says, joining or making it first if need be.
    fn go(&mut self, destination: Destination, cx: &mut Context<Self>) {
        match destination {
            Destination::Channel {
                workspace,
                channel,
                joined: true,
            } => cx.emit(SearchEvent::Channel { workspace, channel }),
            Destination::Channel {
                workspace,
                channel,
                joined: false,
            } => self.send(
                ConversationIntent::JoinChannel { channel },
                Asked::Join(workspace),
                cx,
            ),
            Destination::Dm { channel } => cx.emit(SearchEvent::Dm(channel)),
            Destination::Person { person } => self.write_to(person, cx),
        }
    }

    /// Goes to a search result once its channel's workspace is known.
    fn jump(&mut self, mut jump: Jump, cx: &mut Context<Self>) {
        let (dm, listed) = {
            let engine = self.session.read(cx).engine();
            let listed = engine.workspaces().list().iter().map(|w| w.id).find(|w| {
                engine
                    .channels()
                    .get(*w)
                    .is_some_and(|l| l.channel(jump.channel).is_some())
            });
            (engine.dms().get(jump.channel).is_some(), listed)
        };
        if dm {
            jump.workspace = None;
        } else if let Some(workspace) = listed {
            jump.workspace = Some(workspace);
        } else {
            let channel = jump.channel;
            self.send(
                ConversationIntent::FetchChannelDetails { channel },
                Asked::Where(jump),
                cx,
            );
            return;
        }
        cx.emit(SearchEvent::Jump(jump));
    }

    /// The DM with exactly `person`: the list's, else made.
    fn write_to(&mut self, person: PersonId, cx: &mut Context<Self>) {
        let found = {
            let engine = self.session.read(cx).engine();
            engine.dms().with_exactly(&[person]).map(|d| d.channel)
        };
        match found {
            Some(channel) => cx.emit(SearchEvent::Dm(channel)),
            None => self.send(
                ConversationIntent::OpenDm {
                    people: vec![person],
                },
                Asked::Dm,
                cx,
            ),
        }
    }

    fn send(&mut self, intent: ConversationIntent, asked: Asked, cx: &mut Context<Self>) {
        let answer = self
            .session
            .update(cx, |s, cx| s.handle(Intent::Conversation(intent), cx));
        match answer {
            Outcome::Sent(id) => self.asked.push((id, asked)),
            Outcome::Refused(refusal) => self.say(refusal.message().to_owned(), cx),
            _ => {}
        }
    }

    /// Says `words` politely (the overlay has closed); after `delay-toast` the region goes, so
    /// the same words said again are a change and heard again.
    fn say(&mut self, words: String, cx: &mut Context<Self>) {
        self.speaking = words.into();
        self.said = self.speaking.clone();
        cx.notify();
        let stay: Duration = cx.theme().motion.delay.toast;
        self.quiet = Some(cx.spawn(async move |host, cx| {
            cx.background_executor().timer(stay).await;
            let _ = host.update(cx, |host, cx| {
                host.speaking = SharedString::default();
                cx.notify();
            });
        }));
    }

    /// The join or the DM on its way is done: go there (a failure leaves the place as it was).
    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        let Some(at) = self.asked.iter().position(|(asked, _)| asked == id) else {
            return;
        };
        let (_, asked) = self.asked.remove(at);
        match (asked, result) {
            (Asked::Join(workspace), Ok(Reply::Conversation(ConversationReply::Membership(c)))) => {
                cx.emit(SearchEvent::Channel {
                    workspace,
                    channel: c.id,
                });
            }
            (Asked::Dm, Ok(Reply::Conversation(ConversationReply::Dm(dm)))) => {
                cx.emit(SearchEvent::Dm(dm.channel));
            }
            (Asked::Where(mut jump), Ok(Reply::Conversation(ConversationReply::Details(d)))) => {
                jump.workspace = Some(d.channel.workspace_id);
                cx.emit(SearchEvent::Jump(jump));
            }
            // Not a workspace's channel: a DM's not in the first page of the list.
            (Asked::Where(mut jump), Err(error))
                if error.code() == Some(ServerCode::Known(ErrorCode::NotFound)) =>
            {
                jump.workspace = None;
                cx.emit(SearchEvent::Jump(jump));
            }
            (Asked::Where(_), _) => {
                self.say(
                    kizuna_client_view::channel::words::JUMP_FAILED.to_owned(),
                    cx,
                );
            }
            (_, Err(error)) => self.say(error.message().to_owned(), cx),
            _ => {}
        }
    }

    /// Asks for every workspace's channels and the DM list, unless someone has.
    fn want_places(&self, cx: &mut Context<Self>) {
        let (unasked, dms): (Vec<WorkspaceId>, bool) = {
            let s = self.session.read(cx);
            let channels = s.channels();
            let unasked = s
                .workspaces()
                .list()
                .iter()
                .map(|w| w.id)
                .filter(|&w| !channels.loaded(w) && !channels.fetching(w))
                .collect();
            (unasked, s.engine().dms().wanted())
        };
        self.session.update(cx, |s, cx| {
            for workspace in unasked {
                s.handle(Intent::FetchChannels { workspace }, cx);
            }
            if !dms {
                s.handle(Intent::Conversation(ConversationIntent::FetchDms), cx);
            }
        });
    }
}

impl Render for SearchHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let said = (!self.speaking.is_empty()).then(|| {
            live(
                div()
                    .id("search-host-said")
                    .role(Role::Status)
                    .aria_label(self.speaking.clone())
                    .absolute()
                    .size_0(),
                Politeness::Polite,
            )
        });
        div()
            .absolute()
            .children(said)
            .children(self.switcher.render())
            .children(self.search.render())
    }
}
