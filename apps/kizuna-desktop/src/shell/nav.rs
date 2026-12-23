//! Where the window is: the open workspace, and what the main pane shows (a channel, a DM, the
//! DM list, or a place whose screen isn't built yet). The regions observe it; the shell's own render never reads it.
//!
//! It keeps itself sensible as the data moves: with no workspace open it opens the first one
//! (asking for its channels if nobody has), and with no channel open it opens the workspace's
//! default channel (or its first) once the list is in. A workspace or channel that goes away
//! (left, deleted) is replaced the same way. It also knows whether the open channel is a forum
//! (S16), as the list says.

use gpui::{Context, Entity};
use kizuna_feature_inbox::Target;
use kizuna_session::{
    ChannelId, ChannelKind, Intent, Observed, Session, Topic, WorkspaceId, observe_topic,
};

/// What the main pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Channel(ChannelId),
    /// A DM or group DM (S8), opened with no workspace.
    Dm(ChannelId),
    Inbox,
    Threads,
    /// Saved messages and scheduled ones (S14).
    Saved,
    /// The open workspace's channel browser (S14).
    BrowseChannels,
    DirectMessages,
    Discover,
    /// Create a workspace (or join one).
    NewWorkspace,
    /// The first run (S19) in the pane: the person has no workspace (G80).
    GetStarted,
}

impl Place {
    /// What its heading says (a channel's or a DM's is its name, from its header); the rail's
    /// tiles are named the same ("Create a workspace", "Discover communities": the sample's).
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Channel(_) => "Channel",
            Self::Dm(_) => "Direct message",
            Self::Inbox => "Inbox",
            Self::Threads => "Threads",
            Self::Saved => "Saved",
            Self::BrowseChannels => "Browse channels",
            Self::DirectMessages => "Direct messages",
            Self::Discover => "Discover communities",
            Self::NewWorkspace => "Create a workspace",
            Self::GetStarted => kizuna_client_view::onboarding::first_run::PLACE,
        }
    }

    /// A page no workspace owns: opened before the first workspace is known (an invite link
    /// at launch, the Inbox), it stays as that workspace opens behind it.
    #[must_use]
    pub const fn stays(self) -> bool {
        matches!(
            self,
            Self::Dm(_) | Self::DirectMessages | Self::Inbox | Self::Discover | Self::NewWorkspace
        )
    }

    /// What the main pane says in place of a screen not built yet (docs/04 §9.8: say what it
    /// will do; never hide it).
    ///
    /// **Not in docs/04 yet** (S2's wording, for a later copy pass), here and elsewhere in the
    /// shell:
    /// - the main pane's "Open a channel to read its messages here." while no channel is
    ///   open (`main_pane::NO_CHANNEL`);
    /// - the header's "Call" and "Details" labels (its reason, "Voice calls are coming soon.",
    ///   is docs/04's);
    /// - the right panel's "Close details";
    /// - the landmarks' names "Sidebar" and "Conversation", the splitters' "Sidebar width" and
    ///   "Details width", and the rail's "<the error>. Try again".
    #[must_use]
    pub const fn coming_soon(self) -> Option<&'static str> {
        match self {
            // S9: Threads is the threads inbox.
            // S14: Saved and the browser are the channel feature's.
            // S18: Discover is its page.
            Self::Channel(_)
            | Self::Dm(_)
            | Self::DirectMessages
            | Self::Inbox
            | Self::Threads
            | Self::Saved
            | Self::BrowseChannels
            | Self::Discover => None,
            // S12's page: create one, or join with an invite; S19's first run.
            Self::NewWorkspace | Self::GetStarted => None,
        }
    }
}

pub struct Nav {
    session: Entity<Session>,
    workspace: Option<WorkspaceId>,
    place: Option<Place>,
    /// The open channel is a forum (S16: its grid in place of messages, and no composer), as
    /// the open workspace's list says.
    forum: bool,
    /// The open channel that went (left, deleted, never theirs) and gave way to the workspace's
    /// default one, until something is opened.
    gave_way: Option<ChannelId>,
    _workspaces: Observed,
    /// The open workspace's channels.
    channels: Option<Observed>,
}

impl Nav {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let workspaces = observe_topic(&session, Topic::Workspaces, cx, |nav: &mut Self, _, cx| {
            nav.settle_workspace(cx);
        });
        let mut nav = Self {
            session,
            workspace: None,
            place: None,
            forum: false,
            gave_way: None,
            _workspaces: workspaces,
            channels: None,
        };
        nav.settle_workspace(cx);
        nav
    }

    #[must_use]
    pub const fn workspace(&self) -> Option<WorkspaceId> {
        self.workspace
    }

    #[must_use]
    pub const fn place(&self) -> Option<Place> {
        self.place
    }

    /// The open channel, when the main pane shows one.
    #[must_use]
    pub const fn channel(&self) -> Option<ChannelId> {
        match self.place {
            Some(Place::Channel(channel)) => Some(channel),
            _ => None,
        }
    }

    /// The channel that last went and gave way to the workspace's default one, if nothing was
    /// opened since.
    #[must_use]
    pub const fn gave_way(&self) -> Option<ChannelId> {
        self.gave_way
    }

    /// The open channel, when it is a forum (S16).
    #[must_use]
    pub const fn forum(&self) -> Option<ChannelId> {
        match self.place {
            Some(Place::Channel(channel)) if self.forum => Some(channel),
            _ => None,
        }
    }

    /// Whether the open channel is a forum, as the open workspace's list says; a change
    /// notifies (the main pane and the composer follow).
    fn follow_kind(&mut self, cx: &mut Context<Self>) {
        let forum = match (self.workspace, self.place) {
            (Some(workspace), Some(Place::Channel(open))) => self
                .session
                .read(cx)
                .channels()
                .get(workspace)
                .and_then(|list| list.channel(open))
                .is_some_and(|c| c.kind == ChannelKind::Forum),
            _ => false,
        };
        if forum != self.forum {
            self.forum = forum;
            cx.notify();
        }
    }

    /// Opens workspace `id` at its default channel (or where the list puts first).
    pub fn open_workspace(&mut self, id: WorkspaceId, cx: &mut Context<Self>) {
        if self.workspace == Some(id) && self.place.is_some_and(|p| matches!(p, Place::Channel(_)))
        {
            return;
        }
        self.workspace = Some(id);
        self.place = None;
        self.watch_channels(cx);
        self.settle_place(cx);
        cx.notify();
    }

    /// Shows `place` in the main pane (a channel or a DM opens in the engine too).
    pub fn open(&mut self, place: Place, cx: &mut Context<Self>) {
        self.gave_way = None;
        if let Place::Channel(channel) | Place::Dm(channel) = place {
            self.session.update(cx, |s, cx| s.open_channel(channel, cx));
        }
        if self.place != Some(place) {
            self.place = Some(place);
            cx.notify();
        }
        self.follow_kind(cx);
    }

    /// Opens where a notification happened (S10): its channel in its workspace; a thread's
    /// parent channel (the shell shows the thread itself in the right panel, S9); a DM (or a DM
    /// thread's DM).
    pub fn open_target(&mut self, target: Target, cx: &mut Context<Self>) {
        let (workspace, channel) = match target {
            Target::Channel { workspace, channel } => (workspace, channel),
            Target::Thread {
                workspace: Some(workspace),
                parent,
                ..
            } => (workspace, parent),
            Target::Thread {
                workspace: None,
                parent: channel,
                ..
            }
            | Target::Dm { channel } => {
                self.open(Place::Dm(channel), cx);
                return;
            }
        };
        if self.workspace != Some(workspace) {
            self.workspace = Some(workspace);
            self.place = None;
            self.watch_channels(cx);
        }
        self.open(Place::Channel(channel), cx);
        // A channel no longer in the list gives way to the workspace's default.
        self.settle_place(cx);
        cx.notify();
    }

    /// The workspaces changed: keep one open that still exists.
    fn settle_workspace(&mut self, cx: &mut Context<Self>) {
        let pick = {
            let list = self.session.read(cx).workspaces().list();
            match self.workspace {
                Some(open) if list.iter().any(|w| w.id == open) => return,
                _ => list.first().map(|w| w.id),
            }
        };
        match pick {
            // None was open: a page opened meanwhile (an invite link, the Inbox) stays.
            Some(id) if self.workspace.is_none() && self.place.is_some_and(Place::stays) => {
                self.workspace = Some(id);
                self.watch_channels(cx);
                cx.notify();
            }
            Some(id) => self.open_workspace(id, cx),
            None if self.workspace.is_some() => {
                self.workspace = None;
                self.place = None;
                self.forum = false;
                self.channels = None;
                self.get_started(cx);
                cx.notify();
            }
            None => self.get_started(cx),
        }
    }

    /// None at all (the list is in and empty): the pane shows Get started, the first run, in
    /// place of a channel (G80). The main view stays, so nothing typed elsewhere goes, and the
    /// rail, Direct messages and Settings stay at hand (G133). A place opened since stays.
    fn get_started(&mut self, cx: &mut Context<Self>) {
        let none = {
            let w = self.session.read(cx).workspaces();
            w.list().is_empty() && w.loaded() && !w.fetching()
        };
        if none && matches!(self.place, None | Some(Place::Channel(_))) {
            self.place = Some(Place::GetStarted);
            cx.notify();
        }
    }

    /// Observes the open workspace's channels, asking for them if nobody has.
    fn watch_channels(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace else {
            self.channels = None;
            return;
        };
        self.channels = Some(observe_topic(
            &self.session,
            Topic::Channels(workspace),
            cx,
            |nav: &mut Self, _, cx| {
                nav.settle_place(cx);
                // A channel's kind known only now (a cached launch, a change).
                nav.follow_kind(cx);
            },
        ));
        let asked = {
            let store = self.session.read(cx).channels();
            store.loaded(workspace) || store.fetching(workspace)
        };
        if !asked {
            self.session.update(cx, |s, cx| {
                s.handle(Intent::FetchChannels { workspace }, cx);
            });
        }
    }

    /// The channels changed: keep a channel open that still exists (a place stays).
    fn settle_place(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace else {
            return;
        };
        let pick = {
            let s = self.session.read(cx);
            let Some(list) = s.channels().get(workspace) else {
                return;
            };
            let has = |id: ChannelId| list.channels.iter().any(|c| c.id == id);
            match self.place {
                Some(Place::Channel(open)) if has(open) => return,
                Some(Place::Channel(_)) | None => {}
                Some(_) => return,
            }
            let default = s
                .workspaces()
                .get(workspace)
                .and_then(|w| w.default_channel.as_ref())
                .map(|c| c.id)
                .filter(|&id| has(id));
            default.or_else(|| list.channels.first().map(|c| c.id))
        };
        let went = self.channel();
        match pick {
            Some(channel) => {
                self.open(Place::Channel(channel), cx);
                self.gave_way = went;
            }
            None if self.place.is_some() => {
                self.place = None;
                self.gave_way = went;
                self.follow_kind(cx);
                cx.notify();
            }
            None => {}
        }
    }
}
