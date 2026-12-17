//! Where the window is: the open workspace, and what the main pane shows (a channel, a DM, the
//! DM list, or a place whose screen isn't built yet). The regions observe it; the shell's own render never reads it.
//!
//! It keeps itself sensible as the data moves: with no workspace open it opens the first one
//! (asking for its channels if nobody has), and with no channel open it opens the workspace's
//! default channel (or its first) once the list is in. A workspace or channel that goes away
//! (left, deleted) is replaced the same way.

use gpui::{Context, Entity};
use kizuna_feature_inbox::Target;
use kizuna_session::{ChannelId, Intent, Observed, Session, Topic, WorkspaceId, observe_topic};

/// What the main pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Channel(ChannelId),
    /// A DM or group DM (S8), opened with no workspace.
    Dm(ChannelId),
    Inbox,
    Threads,
    DirectMessages,
    Discover,
    /// Create a workspace (or join one).
    NewWorkspace,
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
            Self::DirectMessages => "Direct messages",
            Self::Discover => "Discover communities",
            Self::NewWorkspace => "Create a workspace",
        }
    }

    /// What the main pane says in place of a screen not built yet (docs/04 §9.8: say what it
    /// will do; never hide it).
    ///
    /// **Not in docs/04 yet** (S2's wording, for a later copy pass), here and elsewhere in the
    /// shell:
    /// - these three sentences;
    /// - the main pane's "Open a channel to read its messages here." while no channel is
    ///   open (`main_pane::NO_CHANNEL`);
    /// - the header's reasons: "The member list is coming soon.", "Pinned messages are coming
    ///   soon." (only "Voice calls are coming soon." is docs/04's), and its "Pinned messages",
    ///   "Call" and "Details" labels;
    /// - the right panel's "Channel details are coming soon: its topic, members, pinned
    ///   messages and files." and "Close details";
    /// - the sidebar's "Workspace menu" and "The workspace menu is coming soon.", and the
    ///   account strip's "Your presence and status are coming soon." and "Status coming soon";
    /// - the landmarks' names "Sidebar" and "Conversation", the splitters' "Sidebar width" and
    ///   "Details width", and the rail's "<the error>. Try again".
    #[must_use]
    pub const fn coming_soon(self) -> Option<&'static str> {
        match self {
            Self::Channel(_) | Self::Dm(_) | Self::DirectMessages | Self::Inbox => None,
            Self::Threads => {
                Some("Threads are coming soon: the conversations you follow, in one list.")
            }
            Self::Discover => {
                Some("Discovering communities is coming soon: find public ones to join.")
            }
            Self::NewWorkspace => {
                Some("Creating a workspace is coming soon: start one, or join with an invite.")
            }
        }
    }
}

pub struct Nav {
    session: Entity<Session>,
    workspace: Option<WorkspaceId>,
    place: Option<Place>,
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
        if let Place::Channel(channel) | Place::Dm(channel) = place {
            self.session.update(cx, |s, cx| s.open_channel(channel, cx));
        }
        if self.place != Some(place) {
            self.place = Some(place);
            cx.notify();
        }
    }

    /// Opens where a notification happened (S10): its channel in its workspace; a thread's
    /// parent channel (the thread's own screen comes with S9); a DM (or a DM thread's DM).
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
            Some(id) => self.open_workspace(id, cx),
            None if self.workspace.is_some() => {
                self.workspace = None;
                self.place = None;
                self.channels = None;
                cx.notify();
            }
            None => {}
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
            |nav: &mut Self, _, cx| nav.settle_place(cx),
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
        match pick {
            Some(channel) => self.open(Place::Channel(channel), cx),
            None if self.place.is_some() => {
                self.place = None;
                cx.notify();
            }
            None => {}
        }
    }
}
