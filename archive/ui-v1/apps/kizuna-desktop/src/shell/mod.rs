//! The app shell (slices 1.9 and 1.10): workspace rail, sidebar, main pane,
//! right panel and status bar, laid out by `ui-kit::shell` for every window
//! size.
//!
//! - **Rail** ([`rail`]): workspaces with unread dots and mention badges;
//!   drag them, or ⌥⇧↑ / ⌥⇧↓, to reorder (saved); **+** adds or joins one;
//!   your avatar opens your menu.
//! - **Sidebar** ([`sidebar`]): the workspace menu, search, Threads / Inbox
//!   / Saved, categories that collapse, channels (unread, muted, private,
//!   mentions) and direct messages with presence. One tab stop: ↑ ↓ move,
//!   ← → collapse and expand, typing jumps.
//! - **Resizing:** the sidebar and right panel have splitters (drag them, or
//!   focus one and use ← →, Home, End; Enter collapses the sidebar).
//! - **Showing and hiding:** ⌘⇧D shows or hides the sidebar (on compact
//!   windows it opens over the main pane), ⌘. the right panel; Esc closes
//!   whichever is over the main pane.
//! - **Saved:** sizes, what is shown and the rail's order are saved and
//!   restored on the next start.
//! - **F6** cycles workspaces → sidebar → messages → composer → details,
//!   skipping what is hidden; each pane remembers where focus was.
//! - **Status bar** ([`status_bar`]): the connection, its round trip and
//!   whether everything is synced.
//! - **Threads & DMs** ([`views`]): a thread (T on a message, a card in
//!   Threads, a forum post) opens in the right panel; ⌘⇧A shows Threads,
//!   ⌘⇧K every DM, ⌘N starts a DM or group DM.
//! - **People** ([`people`]): the members button opens the member list in
//!   the right panel; a member or a message's author opens their profile
//!   card, and from it their full profile; your avatar's menu sets your
//!   presence and status.
//!
//! The content is mock data (`client-core::mock`).

#[cfg(test)]
mod connection_tests;
mod navigate;
mod notifications;
mod overlays;
pub use overlays::Overlay;
mod pages;
mod parts;
pub use pages::PageKind;
mod people;
mod rail;
mod server_channels;
mod server_messages;
mod server_panel;
mod sidebar;
mod status_bar;
mod views;
mod workspaces;

pub use views::Panel;

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window, actions, div,
    prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_client_core::prefs::Prefs;
use kizuna_feature_conversations::{DmList, DmListEvent, ForumEvent, ForumGrid};
use kizuna_feature_messaging::{
    Chrome, Conversation, MessagePane, MessagePaneEvent, ThreadsEvent, ThreadsInbox,
};

use kizuna_ui_kit::avatar::Presence;
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{RovingList, TypeAhead};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::ContextMenu;
use kizuna_ui_kit::overlay::{Dialog, Slot, TriggerBounds, tooltip};
use kizuna_ui_kit::screen::{Place, ScreenInfo};
use kizuna_ui_kit::shell::{
    self, Edge, PANEL_MAX, PANEL_MIN, PaneSizes, Placement, SIDEBAR_MAX, SIDEBAR_MIN,
    ToggleRightPanel, ToggleSidebar, splitter,
};
use kizuna_ui_kit::tokens::{layout, space};
use kizuna_ui_kit::{
    ActiveTheme, Dismiss, FocusNext, FocusPrev, NextRegion, PrevRegion, Shortcut, SizeClass, Theme,
    TypographyExt, a11y, card, shortcuts as registry, text, typography,
};
use serde::{Deserialize, Serialize};

pub use sidebar::{Row, Shortcut as SidebarShortcut};

/// The shell's own parts of the inventory (§6.3 "Shell").
pub const SCREENS: [ScreenInfo; 5] = [
    ScreenInfo {
        id: "shell.rail",
        name: "Workspace rail",
        area: "Shell",
        place: Place::Shell,
        covers: &[
            "Workspace rail",
            "Workspace rail › icons",
            "Workspace rail › unread dot",
            "Workspace rail › mention badge",
            "Workspace rail › drag to reorder",
            "Workspace rail › add/join",
        ],
        path: "F6 to Workspaces",
    },
    ScreenInfo {
        id: "shell.sidebar",
        name: "Sidebar",
        area: "Shell",
        place: Place::Shell,
        covers: &[
            "Sidebar",
            "Sidebar › workspace header menu",
            "Sidebar › search trigger",
            "Sidebar › threads/inbox/saved shortcuts",
            "Sidebar › categories with collapse",
            "Sidebar › channels with unread/muted/private states",
            "Sidebar › DM list with presence",
        ],
        path: "F6 to Sidebar (⌘⇧D shows it)",
    },
    ScreenInfo {
        id: "shell.main",
        name: "Main pane",
        area: "Shell",
        place: Place::Shell,
        covers: &["Main pane"],
        path: "F6 to Messages",
    },
    ScreenInfo {
        id: "shell.right-panel",
        name: "Right panel",
        area: "Shell",
        place: Place::Shell,
        covers: &["Right panel", "Right panel › channel details"],
        path: "⌘. (Channel details)",
    },
    ScreenInfo {
        id: "shell.status-bar",
        name: "Status bar",
        area: "Shell",
        place: Place::Shell,
        covers: &[
            "Status bar",
            "Status bar › connection pill",
            "Status bar › RTT",
            "Status bar › sync state",
            "Status bar › slow down",
        ],
        path: "Along the bottom of the window",
    },
];

/// The panes, in F6 order (§11.2).
pub const REGIONS: [&str; 5] = [WORKSPACES, SIDEBAR, MESSAGES, COMPOSER, DETAILS];
const WORKSPACES: &str = "Workspaces";
const SIDEBAR: &str = "Sidebar";
const MESSAGES: &str = "Messages";
const COMPOSER: &str = "Composer";
const DETAILS: &str = "Details";

/// Saved pane sizes of the main window.
pub const SIZES_KEY: &str = "shell-main";
/// The rail's order (workspace ids, top first).
pub const ORDER_KEY: &str = "rail-order";
/// A change is saved this long after the last one (a drag makes many).
pub const SAVE_DELAY: Duration = Duration::from_millis(400);

actions!(
    shell,
    [
        /// Move the focused workspace up the rail.
        MoveWorkspaceUp,
        /// Move the focused workspace down the rail.
        MoveWorkspaceDown,
        /// Show the threads you're in.
        ShowThreads,
        /// Show every direct conversation.
        ShowDirectMessages,
        /// Start a DM or a group DM.
        NewMessage,
        /// Show your mentions, replies and reactions.
        ShowInbox,
        /// Open your settings.
        ShowSettings,
        /// Go to a channel, DM or person.
        QuickSwitch,
        /// Search messages.
        SearchMessages
    ]
);

/// Key context of the rail's list.
const RAIL: &str = "Rail";

/// The shell's shortcuts (the kit's `ui-kit::shell` adds ⌘⇧D and ⌘.).
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const LAYOUT: &str = "Layout";
    const GO: &str = "Going places";
    vec![
        Shortcut::new::<MoveWorkspaceUp>(
            "shell.move-workspace-up",
            "Move a workspace up the rail",
            LAYOUT,
            "alt-shift-up",
            Some(RAIL),
        ),
        Shortcut::new::<MoveWorkspaceDown>(
            "shell.move-workspace-down",
            "Move a workspace down the rail",
            LAYOUT,
            "alt-shift-down",
            Some(RAIL),
        ),
        Shortcut::new::<ShowThreads>(
            "shell.threads",
            "All threads",
            GO,
            "secondary-shift-a",
            Some(SHELL),
        ),
        Shortcut::new::<ShowDirectMessages>(
            "shell.direct-messages",
            "All direct messages",
            GO,
            "secondary-shift-k",
            Some(SHELL),
        ),
        Shortcut::new::<ShowInbox>("shell.inbox", "Inbox", GO, "secondary-shift-i", Some(SHELL)),
        Shortcut::new::<QuickSwitch>(
            "overlays.quick-switcher",
            "Go to a channel, DM or person",
            GO,
            "secondary-k",
            Some(SHELL),
        ),
        Shortcut::new::<SearchMessages>(
            "overlays.search",
            "Search messages",
            GO,
            "secondary-f",
            Some(SHELL),
        ),
        Shortcut::new::<ShowSettings>("shell.settings", "Settings", GO, "secondary-,", Some(SHELL)),
        Shortcut::new::<NewMessage>(
            "shell.new-message",
            "New message",
            GO,
            "secondary-n",
            Some(SHELL),
        ),
    ]
}

/// Key context of the whole shell.
const SHELL: &str = "Shell";

/// What the shell asks of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellEvent {
    /// Back to onboarding.
    SignOut,
    /// Create or join another workspace.
    AddWorkspace,
    /// The Developer menu's "Go to a screen".
    GoToScreen,
}

/// What the main pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Route {
    Channel(&'static str),
    Dm(&'static str),
    Threads,
    Inbox,
    Saved,
    /// Every direct conversation.
    DirectMessages,
}

/// A workspace on the rail.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkspaceRow {
    id: SharedString,
    name: SharedString,
    initials: SharedString,
    unread: bool,
    mentions: u32,
    source: workspaces::Source,
}

impl WorkspaceRow {
    /// What a screen reader hears: "Design guild, 3 mentions", and
    /// "Design guild, sample, 3 mentions" beside real workspaces.
    fn label(&self) -> String {
        let name = if self.source == workspaces::Source::Sample {
            format!("{}, sample", self.name)
        } else {
            self.name.to_string()
        };
        match (self.mentions, self.unread) {
            (0, false) => name,
            (0, true) => format!("{name}, unread messages"),
            (1, _) => format!("{name}, 1 mention"),
            (n, _) => format!("{name}, {n} mentions"),
        }
    }
}

/// The made-up workspaces (the simulation's; samples beside real ones).
fn made_up_workspaces(source: workspaces::Source) -> impl Iterator<Item = WorkspaceRow> {
    mock::WORKSPACES.iter().map(move |w| WorkspaceRow {
        id: w.id.into(),
        name: w.name.into(),
        initials: w.initials.into(),
        unread: w.unread,
        mentions: w.mentions,
        source,
    })
}

/// The rail's order, saved between runs.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RailOrder {
    pub ids: Vec<String>,
}

pub struct ShellView {
    root: FocusHandle,
    regions: Regions,
    sizes: PaneSizes,
    /// A compact window's sidebar, opened over the main pane.
    sidebar_peek: bool,
    /// A pane just opened: focus goes into it once it is drawn.
    enter: Option<&'static str>,
    // rail
    workspaces: Vec<WorkspaceRow>,
    /// The person picked a workspace (so a list arriving doesn't move them).
    chose_workspace: bool,
    /// A real workspace's channel list: the open channel, collapsed
    /// categories, the rows' focus.
    server: server_channels::ServerChannels,
    /// A real workspace's "Invite people" (under its empty channel).
    server_invite: FocusHandle,
    /// Real channels' message lists and composers.
    server_messages: server_messages::ServerMessages,
    rail: RovingList,
    workspace: SharedString,
    add_workspace: FocusHandle,
    me_button: FocusHandle,
    me_at: TriggerBounds,
    me_menu: Slot<ContextMenu>,
    // sidebar
    rows: HashMap<Row, FocusHandle>,
    active_row: Row,
    collapsed: BTreeSet<Row>,
    type_ahead: TypeAhead,
    header_button: FocusHandle,
    header_at: TriggerBounds,
    header_menu: Slot<ContextMenu>,
    search_button: FocusHandle,
    // main pane and panel
    route: Route,
    /// The conversation's header, messages and composer.
    pane: Entity<MessagePane>,
    /// The sidebar and the right panel opening and closing.
    sidebar_motion: shell::PaneMotion,
    right_motion: shell::PaneMotion,
    /// The rail and the sidebar, as cached views (see [`parts`]).
    rail_part: Entity<parts::ShellPart>,
    sidebar_part: Entity<parts::ShellPart>,
    /// What the right panel shows, and its subscriptions.
    panel: Panel,
    panel_events: Vec<Subscription>,
    /// A profile card, over everything.
    profile_card: Slot<kizuna_ui_kit::overlay::Popover>,
    card_person: Option<&'static str>,
    /// The "Set a status" dialog, and the editor in it.
    status_dialog: Slot<Dialog>,
    threads: Entity<ThreadsInbox>,
    dm_list: Entity<DmList>,
    /// Mentions, replies and reactions, and how many are unread.
    inbox: Entity<kizuna_feature_notifications::Inbox>,
    inbox_unread: u32,
    /// The notification preview, over the window's top-right.
    notice: Option<notifications::NoticeOverlay>,
    /// The "Do not disturb schedule" dialog, and the editor in it.
    dnd_dialog: Slot<Dialog>,
    dnd_view: Option<Entity<kizuna_feature_notifications::DndSchedule>>,
    /// The shell's one dialog (switcher, search, invite, create, confirm),
    /// and what it shows.
    dialog: Slot<Dialog>,
    dialog_for: Option<overlays::Overlay>,
    /// The full emoji picker.
    emoji: Slot<kizuna_ui_kit::overlay::Popover>,
    toaster: Entity<kizuna_ui_kit::overlay::Toaster>,
    /// A page in place of the sidebar, main pane and right panel.
    page: Option<pages::HostedPage>,
    forum: Entity<ForumGrid>,
    /// The "New message" dialog, and the picker in it.
    new_dm: Slot<Dialog>,
    new_dm_view: Option<Entity<kizuna_feature_conversations::NewDm>>,
    /// Focus this once the next frame is drawn (a control just shown).
    focus_after_render: Option<FocusHandle>,
    sidebar_splitter: FocusHandle,
    right_splitter: FocusHandle,
    close_details: FocusHandle,
    /// Channel details' Members, Pinned messages and Files buttons.
    details_links: [FocusHandle; 3],
    prefs: Option<Prefs>,
    saving: Option<Task<()>>,
    size_class: SizeClass,
    _subscriptions: Vec<Subscription>,
}

use kizuna_ui_kit::focus::Regions;

/// The rail's order: the person's, so it's kept (and wiped) with their
/// account. Builds before slice 3.3 kept it beside the device's state: it
/// moves once.
fn rail_order(prefs: &Prefs) -> Option<RailOrder> {
    let account = prefs.account();
    if let Some(order) = account.load::<RailOrder>(ORDER_KEY) {
        return Some(order);
    }
    let old = prefs.load::<RailOrder>(ORDER_KEY)?;
    match account
        .save(ORDER_KEY, &old)
        .and_then(|()| prefs.remove(ORDER_KEY))
    {
        Ok(()) => {}
        Err(err) => log::warn!("moving the rail's order: {err}"),
    }
    Some(old)
}

impl ShellView {
    /// The shell, with sizes and the rail's order from `prefs` (none:
    /// defaults, nothing saved).
    pub fn new(prefs: Option<Prefs>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sizes = prefs
            .as_ref()
            .and_then(|p| p.load::<PaneSizes>(SIZES_KEY))
            .unwrap_or_default()
            .sanitized();
        let workspaces = workspaces::initial_rows(prefs.as_ref(), cx);
        let workspace = workspaces::first_choice(&workspaces);
        let pane = cx.new(|cx| MessagePane::new(Conversation::Channel("design"), window, cx));
        // The Messages region holds just the list (the channel header is
        // outside it), so entering it lands on the list.
        let regions = Regions::new(&REGIONS, cx);
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let rail = rail::list(&workspaces, &workspace, cx);
        let route = Route::Channel("design");
        let threads = cx.new(ThreadsInbox::new);
        let dm_list = cx.new(|cx| DmList::new(window, cx));
        let forum = cx.new(ForumGrid::new);
        let inbox = cx.new(|cx| kizuna_feature_notifications::Inbox::new(window, cx));
        let inbox_unread = inbox.read(cx).unread();
        let rows = sidebar::all_rows()
            .into_iter()
            .map(|row| (row, cx.focus_handle()))
            .collect();
        let mut subscriptions = vec![
            // The pane's pieces are drawn here: draw again when it changes.
            cx.observe(&pane, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &pane,
                window,
                |view, _, event: &MessagePaneEvent, window, cx| {
                    view.pane_event(event, window, cx);
                },
            ),
            cx.subscribe_in(&threads, window, |view, _, e: &ThreadsEvent, window, cx| {
                view.threads_event(e, window, cx);
            }),
            cx.subscribe_in(&dm_list, window, |view, _, e: &DmListEvent, window, cx| {
                view.dm_list_event(*e, window, cx);
            }),
            cx.subscribe_in(&forum, window, |view, _, e: &ForumEvent, window, cx| {
                view.forum_event(*e, window, cx);
            }),
            cx.subscribe_in(
                &inbox,
                window,
                |view, _, e: &kizuna_feature_notifications::InboxEvent, window, cx| {
                    view.inbox_event(*e, window, cx);
                },
            ),
            // A pane vanished with focus in it: continue in the messages.
            cx.on_focus_lost(window, |view, window, cx| {
                view.regions.focus(MESSAGES, window, cx);
            }),
            kizuna_ui_kit::theme::follow_system_appearance(window, cx),
            a11y::follow(window, cx),
        ];
        // The rail and the sidebar are cached views drawn from the shell:
        // when it changes, so may they.
        subscriptions.push(cx.observe_self(|view, cx| {
            view.rail_part.update(cx, |_, cx| cx.notify());
            view.sidebar_part.update(cx, |_, cx| cx.notify());
        }));
        // The panes as the window first shows them: at rest, not animating in.
        let at_start = shell::arrange(
            sizes,
            f32::from(window.viewport_size().width),
            SizeClass::of(window),
            false,
        );
        let me = cx.weak_entity();
        let rail_part = cx.new(|_| parts::ShellPart::new(me.clone(), parts::Part::Rail));
        let sidebar_part = cx.new(|_| parts::ShellPart::new(me, parts::Part::Sidebar));
        // The status bar shows the connection: draw again when it changes.
        if let Some(session) = kizuna_session::session(cx) {
            subscriptions.push(cx.observe(&session, |_, _, cx| cx.notify()));
            // Real channels' messages and their authors' names.
            subscriptions.push(
                cx.subscribe(&session, |view, _, e: &kizuna_session::SessionEvent, cx| {
                    view.server_session_event(e, cx)
                }),
            );
        }
        // The rail follows the person's workspaces on the server.
        subscriptions.extend(workspaces::follow(cx));
        Self {
            root: cx.focus_handle(),
            regions,
            sizes,
            sidebar_peek: false,
            enter: None,
            workspaces,
            chose_workspace: false,
            server: server_channels::ServerChannels::default(),
            server_invite: stop(cx),
            server_messages: server_messages::ServerMessages::default(),
            rail,
            workspace,
            add_workspace: stop(cx),
            me_button: stop(cx),
            me_at: TriggerBounds::default(),
            me_menu: Slot::default(),
            rows,
            active_row: Row::Channel("design"),
            collapsed: BTreeSet::new(),
            type_ahead: TypeAhead::default(),
            header_button: stop(cx),
            header_at: TriggerBounds::default(),
            header_menu: Slot::default(),
            search_button: stop(cx),
            route,
            pane,
            rail_part,
            sidebar_part,
            sidebar_motion: shell::PaneMotion::new(at_start.sidebar),
            right_motion: shell::PaneMotion::new(at_start.right),
            panel: Panel::Details,
            panel_events: Vec::new(),
            profile_card: Slot::default(),
            card_person: None,
            status_dialog: Slot::default(),
            threads,
            dm_list,
            forum,
            inbox,
            inbox_unread,
            notice: None,
            dnd_dialog: Slot::default(),
            dnd_view: None,
            page: None,
            dialog: Slot::default(),
            dialog_for: None,
            emoji: Slot::default(),
            toaster: cx.new(|_| kizuna_ui_kit::overlay::Toaster::new()),
            new_dm: Slot::default(),
            new_dm_view: None,
            focus_after_render: None,
            sidebar_splitter: stop(cx),
            right_splitter: stop(cx),
            close_details: stop(cx),
            details_links: [stop(cx), stop(cx), stop(cx)],
            prefs,
            saving: None,
            size_class: SizeClass::of(window),
            _subscriptions: subscriptions,
        }
    }

    #[must_use]
    pub fn root_focus(&self) -> &FocusHandle {
        &self.root
    }

    #[must_use]
    pub fn sizes(&self) -> PaneSizes {
        self.sizes
    }

    #[must_use]
    pub fn sidebar_peek(&self) -> bool {
        self.sidebar_peek
    }

    #[must_use]
    pub fn route(&self) -> Route {
        self.route
    }

    /// The rail's workspace names, top first.
    #[must_use]
    pub fn workspace_names(&self) -> Vec<SharedString> {
        self.workspaces.iter().map(|w| w.name.clone()).collect()
    }

    /// The pane holding focus.
    #[must_use]
    pub fn current_region(&self, window: &Window, cx: &App) -> Option<&'static str> {
        self.regions.current(window, cx)
    }

    /// What has focus, for tests: `"channel:design"`, `"splitter:Sidebar"`…
    #[must_use]
    pub fn focused_name(&self, window: &Window, cx: &App) -> Option<String> {
        let named = [
            ("splitter:Sidebar", &self.sidebar_splitter),
            ("splitter:Details", &self.right_splitter),
        ];
        if let Some((name, _)) = named.iter().find(|(_, h)| h.is_focused(window)) {
            return Some((*name).to_owned());
        }
        let pane = self.pane.read(cx);
        if pane.list().focus_handle(cx).is_focused(window) {
            return Some("messages".into());
        }
        if pane.composer().read(cx).focus_handle().is_focused(window) {
            return Some("composer".into());
        }
        if let Some(thread) = self.thread() {
            let thread = thread.read(cx);
            if thread.list().focus_handle(cx).is_focused(window) {
                return Some("thread".into());
            }
            if thread.composer().read(cx).focus_handle().is_focused(window) {
                return Some("thread-composer".into());
            }
        }
        kizuna_ui_kit::focus::focused_name(window, cx).map(|n| n.to_string())
    }

    /// Shows `route` in the main pane.
    pub fn open(&mut self, route: Route, cx: &mut Context<Self>) {
        self.route = route;
        if let Some(row) = sidebar::row_of(route) {
            self.active_row = row;
        }
        let conversation = match route {
            Route::Channel(id) => Some(Conversation::Channel(id)),
            Route::Dm(id) => Some(Conversation::Dm(id)),
            Route::Threads | Route::Inbox | Route::Saved | Route::DirectMessages => None,
        };
        if route == Route::DirectMessages {
            self.dm_list.update(cx, |v, cx| v.refresh(cx));
        }
        if let Some(conversation) = conversation {
            self.pane.update(cx, |p, cx| p.show(conversation, cx));
        }
        cx.notify();
    }

    /// The message pane.
    #[must_use]
    pub fn pane(&self) -> &Entity<MessagePane> {
        &self.pane
    }

    /// Applies a change to the sizes and saves it shortly after.
    fn change(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut PaneSizes)) {
        let before = self.sizes;
        f(&mut self.sizes);
        self.sizes = self.sizes.sanitized();
        if self.sizes == before {
            return;
        }
        cx.notify();
        let Some(prefs) = self.prefs.clone() else {
            return;
        };
        let sizes = self.sizes;
        // Replacing the task cancels the save of the previous change.
        self.saving = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            if let Err(err) = prefs.save(SIZES_KEY, &sizes) {
                log::warn!("saving pane sizes: {err}");
            }
        }));
    }

    /// Saves the rail's order (a reorder is one deliberate act: at once).
    fn save_order(&self, _: &mut Context<Self>) {
        let Some(prefs) = &self.prefs else { return };
        let order = RailOrder {
            ids: self.workspaces.iter().map(|w| w.id.to_string()).collect(),
        };
        if let Err(err) = prefs.account().save(ORDER_KEY, &order) {
            log::warn!("saving the rail's order: {err}");
        }
    }

    /// ⌘⇧D: a compact window opens the sidebar over the main pane; wider
    /// ones collapse or restore it.
    pub fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.size_class == SizeClass::Compact {
            self.sidebar_peek = !self.sidebar_peek;
            if self.sidebar_peek {
                self.enter_after_render(SIDEBAR, window, cx);
            }
            cx.notify();
        } else {
            self.change(cx, |s| s.sidebar_collapsed = !s.sidebar_collapsed);
        }
    }

    /// ⌘.: opens the right panel (focus goes in) or closes it.
    pub fn toggle_right_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = !self.sizes.right_open;
        self.change(cx, |s| s.right_open = open);
        if open {
            self.enter_after_render(DETAILS, window, cx);
        }
    }

    /// Focuses region `name` once it is drawn.
    fn enter_after_render(&mut self, name: &'static str, _: &mut Window, cx: &mut Context<Self>) {
        self.enter = Some(name);
        cx.notify();
    }

    /// Esc: closes what is over the main pane.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let arrangement = self.arrangement(window);
        if self.sidebar_peek {
            self.sidebar_peek = false;
            self.regions.focus(MESSAGES, window, cx);
            cx.notify();
        } else if matches!(arrangement.right, Placement::Overlay(_)) {
            self.change(cx, |s| s.right_open = false);
            self.regions.focus(MESSAGES, window, cx);
        } else {
            cx.propagate();
        }
    }

    fn arrangement(&self, window: &Window) -> shell::Arrangement {
        shell::arrange(
            self.sizes,
            f32::from(window.viewport_size().width),
            SizeClass::of(window),
            self.sidebar_peek,
        )
    }

    // ── main pane and right panel ───────────────────────────────────────

    /// The heading and topic of the current route.
    fn title(&self) -> (String, String) {
        match self.route {
            Route::Channel(id) => {
                let ch = mock::channel_by_id(id);
                (format!("# {}", ch.name), ch.topic.to_owned())
            }
            Route::Dm(id) => {
                let dm = mock::dm_by_id(id);
                (mock::dm_title(dm), "Direct message".to_owned())
            }
            Route::Threads => ("Threads".into(), "Threads you follow".into()),
            Route::DirectMessages => (
                "Direct messages".into(),
                "Everyone you talk with directly".into(),
            ),
            Route::Inbox => ("Inbox".into(), "Mentions, replies and reactions".into()),
            Route::Saved => ("Saved".into(), "Messages you saved for later".into()),
        }
    }

    fn main_pane(
        &mut self,
        theme: &Theme,
        compact: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = theme.colors;
        let (title, topic) = self.title();
        let main = div()
            .id("main")
            .debug_selector(|| "main".into())
            .relative()
            .child(kizuna_ui_kit::screen::marker("shell.main", cx))
            .role(Role::Main)
            .aria_label(title.clone())
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(c.bg_app);
        // F6 into Messages lands on the route's main control.
        let entry = match self.route {
            Route::Threads => self.threads.focus_handle(cx),
            Route::DirectMessages => self.dm_list.focus_handle(cx),
            Route::Inbox => self.inbox.focus_handle(cx),
            _ if self.is_forum() => self.forum.focus_handle(cx),
            _ => self.pane.read(cx).list().focus_handle(cx),
        };
        self.regions.set_entry(MESSAGES, &entry);
        let route_view = self.route_view();
        let region = |id: &'static str, name: &'static str| {
            div()
                .id(id)
                .track_focus(self.regions.container(name))
                .w_full()
                .flex()
                .justify_center()
        };
        if let Some(view) = route_view {
            // Threads and Direct messages: lists with their own headers.
            return main
                .child(
                    region("messages-region", MESSAGES)
                        .flex_1()
                        .min_h_0()
                        .child(view),
                )
                .into_any_element();
        }
        if self.route == Route::Saved {
            // Nothing saved yet: saving messages comes with the server.
            return main
                .child(kizuna_ui_kit::screen::header(
                    "channel-title",
                    title,
                    1,
                    theme,
                ))
                .child(
                    region("messages-region", MESSAGES)
                        .flex_1()
                        .min_h_0()
                        .child(kizuna_ui_kit::status::empty_state(
                            "route-placeholder",
                            Icon::Inbox,
                            topic,
                            "Saving messages for later comes in a later phase.",
                            theme,
                        )),
                )
                .into_any_element();
        }
        let chrome = Chrome {
            compact,
            sidebar_open: self.sidebar_peek,
            details_open: self.sizes.right_open,
        };
        if self.is_forum() {
            // A forum channel: its posts as cards; each opens as a thread.
            let header = self.pane.update(cx, |p, cx| p.header(chrome, cx));
            return main
                .child(header)
                .child(
                    region("messages-region", MESSAGES)
                        .flex_1()
                        .min_h_0()
                        .child(self.forum_view()),
                )
                .into_any_element();
        }
        let (header, messages, composer) = self.pane.update(cx, |p, cx| {
            (
                p.header(chrome, cx),
                p.messages(cx),
                p.composer_area(window, cx),
            )
        });
        main.child(header)
            .child(
                region("messages-region", MESSAGES)
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .size_full()
                            .max_w(px(layout::READING_MAX))
                            .child(messages),
                    ),
            )
            .child(
                region("composer-region", COMPOSER).flex_none().child(
                    div()
                        .w_full()
                        .max_w(px(layout::READING_MAX))
                        .child(composer),
                ),
            )
            .into_any_element()
    }

    fn details(&self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = theme.colors;
        let panel = |label: &'static str| {
            div()
                .id("details")
                .debug_selector(|| "details".into())
                .track_focus(self.regions.container(DETAILS))
                .role(Role::Complementary)
                .aria_label(label)
                .size_full()
                .bg(c.bg_raised)
        };
        match &self.panel {
            Panel::Thread(thread) => {
                let thread = thread.clone();
                return panel("Thread")
                    .child(self.thread_panel(&thread, window, cx))
                    .into_any_element();
            }
            Panel::Members(list) => {
                return panel("Members").child(list.clone()).into_any_element();
            }
            Panel::Profile(profile) => {
                return panel("Profile").child(profile.clone()).into_any_element();
            }
            Panel::Side(side) => {
                let label = match side.read(cx).kind() {
                    kizuna_feature_messaging::PanelKind::Pins => "Pinned messages",
                    kizuna_feature_messaging::PanelKind::Files => "Files",
                };
                return panel(label).child(side.clone()).into_any_element();
            }
            // A real workspace's (drawn by `server_details`).
            Panel::Details | Panel::Soon(_) => {}
        }
        let (title, topic) = self.title();
        let members = match self.route {
            Route::Channel(id) => format!("{} members", mock::channel_by_id(id).members),
            _ => String::new(),
        };
        div()
            .id("details")
            .debug_selector(|| "details".into())
            .track_focus(self.regions.container(DETAILS))
            .role(Role::Complementary)
            .aria_label("Channel details")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(c.bg_raised)
            .child(kizuna_ui_kit::screen::marker("shell.right-panel", cx))
            .child(
                kizuna_ui_kit::screen::header("details-title", "Channel details", 2, theme).child(
                    tooltip(
                        "tip-close-details",
                        "Close details",
                        registry::display(cx, "shell.toggle-right-panel").map(Into::into),
                        &self.close_details,
                        icon_button(
                            "close-details",
                            Icon::X,
                            "Close details",
                            &self.close_details,
                            theme,
                        )
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.change(cx, |s| s.right_open = false);
                            view.regions.focus(MESSAGES, window, cx);
                        })),
                    ),
                ),
            )
            .child(
                div()
                    .p(px(space::S4))
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child(text::readable("details-name", title, text::strong, theme))
                    .child(text::readable(
                        "details-topic",
                        topic,
                        text::secondary,
                        theme,
                    ))
                    .when(!members.is_empty(), |d| {
                        d.child(text::readable(
                            "details-members",
                            members,
                            text::muted,
                            theme,
                        ))
                    })
                    .when(matches!(self.route, Route::Channel(_)), |d| {
                        d.child(self.details_links(theme, cx))
                    }),
            )
            .into_any_element()
    }

    fn sidebar_splitter(&self, width: Option<f32>, this: WeakEntity<Self>) -> AnyElement {
        splitter(
            "sidebar-splitter",
            "Sidebar width",
            &self.sidebar_splitter,
            Edge::Right,
            width,
            self.sizes.sidebar,
            (SIDEBAR_MIN, SIDEBAR_MAX, layout::SIDEBAR),
            move |width, _, cx| {
                this.update(cx, |view, cx| {
                    view.change(cx, |s| match width {
                        Some(w) => {
                            s.sidebar = w;
                            s.sidebar_collapsed = false;
                        }
                        None => s.sidebar_collapsed = true,
                    });
                })
                .ok();
            },
        )
        .collapsible()
        .into_any_element()
    }

    fn right_splitter(&self, width: f32, this: WeakEntity<Self>) -> AnyElement {
        splitter(
            "right-splitter",
            "Details width",
            &self.right_splitter,
            Edge::Left,
            Some(width),
            self.sizes.right,
            (PANEL_MIN, PANEL_MAX, layout::PANEL),
            move |width, _, cx| {
                if let Some(w) = width {
                    this.update(cx, |view, cx| view.change(cx, |s| s.right = w))
                        .ok();
                }
            },
        )
        .into_any_element()
    }
}

/// The kit's presence for a mock person's.
#[must_use]
pub fn presence(p: mock::Presence) -> Presence {
    match p {
        mock::Presence::Online => Presence::Online,
        mock::Presence::Idle => Presence::Idle,
        mock::Presence::DoNotDisturb => Presence::DoNotDisturb,
        mock::Presence::Offline => Presence::Offline,
    }
}

/// A pane drawn over the main pane, on the kit's floating surface: from
/// `left` px, or against the right edge.
fn overlay(id: &'static str, theme: &Theme, width: f32, left: Option<f32>) -> Stateful<Div> {
    let base = card::floating(theme)
        .id(id)
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(width))
        // The pane's own fill stops at the surface's rounded corners.
        .overflow_hidden();
    match left {
        Some(x) => base.left(px(x)),
        None => base.right_0(),
    }
}

impl ShellView {
    /// The sidebar, the main pane and the right panel, as the window's
    /// size arranges them: a sample workspace's, or `server`'s (a real
    /// workspace's sidebar and main pane).
    fn panes(
        &mut self,
        mut row: Div,
        arrangement: shell::Arrangement,
        server: Option<server_channels::ServerParts>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let this = cx.entity().downgrade();
        let theme = theme.clone();
        // Where each pane is drawn this frame, and how far open: a pane
        // being shown or hidden moves on the gentle spring (§7).
        let sidebar = self.sidebar_motion.frame(arrangement.sidebar, window, cx);
        let right = self.right_motion.frame(arrangement.right, window, cx);
        let (mut server_sidebar, server_main, server_channel) = match server {
            Some(p) => (Some(p.sidebar), Some(p.main), Some(p.channel)),
            None => (None, None, None),
        };
        // Drawn once a frame, docked or over the main pane.
        let mut sidebar_view = |view: &Self| -> AnyElement {
            match server_sidebar.take() {
                Some(server) => server,
                None => view
                    .sidebar_part
                    .clone()
                    .cached(parts::ShellPart::style(parts::Part::Sidebar))
                    .into_any_element(),
            }
        };
        if let Some((Placement::Docked(w), open)) = sidebar {
            // Narrower as it closes; its content slides out to the left
            // rather than squeezing.
            row = row.child(docked(
                w,
                open,
                Side::Left,
                div()
                    .size_full()
                    .child(sidebar_view(self))
                    .child(kizuna_ui_kit::screen::marker("shell.sidebar", cx)),
            ));
        }
        if arrangement.sidebar_splitter {
            let width = match arrangement.sidebar {
                Placement::Docked(w) => Some(w),
                _ => None,
            };
            row = row.child(self.sidebar_splitter(width, this.clone()));
        }
        let compact = self.size_class == SizeClass::Compact;
        row = row.child(match server_main {
            Some(main) => main,
            None => self.main_pane(&theme, compact, window, cx),
        });
        let details =
            |view: &mut Self, window: &mut Window, cx: &mut Context<Self>| match &server_channel {
                Some(channel) => view.server_details(channel.as_ref(), &theme, window, cx),
                None => view.details(&theme, window, cx),
            };
        if let Some((Placement::Docked(w), open)) = right {
            if let Placement::Docked(_) = arrangement.right {
                row = row.child(self.right_splitter(w, this.clone()));
            }
            row = row.child(docked(w, open, Side::Right, details(self, window, cx)));
        }
        // Panes over the main pane come last, so they are on top, over a
        // scrim that dims what they cover; a click on it closes them. A pane
        // on its way out takes no clicks.
        let over = |p: Option<(Placement, f32)>| match p {
            Some((Placement::Overlay(_), open)) => open,
            _ => 0.0,
        };
        let dim = over(sidebar).max(over(right));
        if dim > 0.0 {
            let right_over = matches!(arrangement.right, Placement::Overlay(_));
            let sidebar_over = matches!(arrangement.sidebar, Placement::Overlay(_));
            row = row.child(
                kizuna_ui_kit::overlay::scrim("overlay-scrim", &theme)
                    .debug_selector(|| "overlay-scrim".into())
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(layout::RAIL))
                    .right_0()
                    .opacity(dim)
                    .when(right_over || sidebar_over, |d| {
                        d.on_click(cx.listener(move |v, _, window, cx| {
                            if right_over {
                                v.toggle_right_panel(window, cx);
                            } else {
                                v.sidebar_peek = false;
                                cx.notify();
                            }
                        }))
                    }),
            );
        }
        if let Some((Placement::Overlay(w), open)) = sidebar {
            let pane = overlay("sidebar-overlay", &theme, w, Some(0.0))
                .left(px(-(1.0 - open) * w))
                .child(sidebar_view(self))
                .child(kizuna_ui_kit::screen::marker("shell.sidebar", cx));
            // It slides out from behind the rail, so it never covers it.
            row = row.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(layout::RAIL))
                    .right_0()
                    .when(open < 1.0, |d| d.overflow_hidden())
                    .child(pane),
            );
        }
        if let Some((Placement::Overlay(w), open)) = right {
            // In from the window's right edge.
            row = row.child(
                overlay("details-overlay", &theme, w, None)
                    .right(px(-(1.0 - open) * w))
                    .child(details(self, window, cx)),
            );
        }
        row
    }
}

/// Which side of the window a docked pane sits on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

/// A pane beside the main pane, `w` wide when open. Part open, it is that
/// share of `w` wide and its content (always `w` wide, so nothing reflows)
/// slides in from its window edge.
fn docked(w: f32, open: f32, side: Side, content: impl IntoElement) -> Div {
    let moving = open < 1.0;
    div()
        .flex_none()
        .w(px(w * open))
        .h_full()
        .when(moving, |d| d.overflow_hidden())
        .child(
            div()
                .relative()
                .flex_none()
                .w(px(w))
                .h_full()
                .when(moving && side == Side::Left, |d| {
                    d.left(px(-(1.0 - open) * w))
                })
                .child(content),
        )
}

impl EventEmitter<ShellEvent> for ShellView {}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.size_class = SizeClass::of(window);
        if self.size_class != SizeClass::Compact {
            self.sidebar_peek = false;
        }
        self.rail.sync(window);
        self.sync_rows(window);
        self.sync_server_rows(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let arrangement = self.arrangement(window);
        if let Some(name) = self.enter.take() {
            // After this frame, which draws the pane.
            cx.defer_in(window, move |view, window, cx| {
                view.regions.focus(name, window, cx);
            });
        }
        if let Some(handle) = self.focus_after_render.take() {
            cx.defer_in(window, move |_, window, cx| window.focus(&handle, cx));
        }

        let mut row = div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                self.rail_part
                    .clone()
                    .cached(parts::ShellPart::style(parts::Part::Rail)),
            )
            .child(kizuna_ui_kit::screen::marker("shell.rail", cx));
        if let Some(page) = self.render_page(cx) {
            row = row.child(page);
        } else {
            // A real workspace is laid out as a sample is: the same panes,
            // splitters and panels, with its own content.
            let server = self
                .server_workspace(cx)
                .map(|open| self.render_server_workspace(&open, &theme, window, cx));
            row = self.panes(row, arrangement, server, &theme, window, cx);
        }

        div()
            .id("shell")
            .key_context("Shell")
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .type_style(&typography::BODY)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|view, _: &NextRegion, window, cx| {
                view.regions.cycle(true, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|view, _: &PrevRegion, window, cx| {
                view.regions.cycle(false, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|view, _: &ToggleSidebar, window, cx| {
                view.toggle_sidebar(window, cx);
            }))
            .on_action(cx.listener(|view, _: &ToggleRightPanel, window, cx| {
                view.toggle_right_panel(window, cx);
            }))
            .on_action(cx.listener(|view, _: &Dismiss, window, cx| view.dismiss(window, cx)))
            .on_action(cx.listener(|view, _: &ShowThreads, window, cx| {
                view.go(Route::Threads, window, cx);
            }))
            .on_action(cx.listener(|view, _: &ShowDirectMessages, window, cx| {
                view.go(Route::DirectMessages, window, cx);
            }))
            .on_action(cx.listener(|view, _: &ShowInbox, window, cx| {
                view.show_inbox(window, cx);
            }))
            .on_action(cx.listener(|view, _: &QuickSwitch, window, cx| {
                view.open_switcher(window, cx);
            }))
            .on_action(cx.listener(|view, _: &SearchMessages, window, cx| {
                view.open_message_search(None, window, cx);
            }))
            .on_action(cx.listener(|view, _: &ShowSettings, window, cx| {
                view.open_settings(None, window, cx);
            }))
            .on_action(cx.listener(|view, _: &NewMessage, window, cx| {
                view.new_message(window, cx);
            }))
            .child(row)
            .child(status_bar::status_bar(&theme, cx))
            .children(self.me_menu.render())
            .children(self.header_menu.render())
            .children(self.server_message_menu())
            .children(self.pane.read(cx).overlays())
            .children(
                self.thread()
                    .map(|t| t.read(cx).overlays())
                    .unwrap_or_default(),
            )
            .children(self.new_dm.render())
            .children(self.status_dialog.render())
            .children(self.profile_card.render())
            .children(self.dnd_dialog.render())
            .children(self.dialog.render())
            .children(self.emoji.render())
            .child(self.toaster.clone())
            .children(self.render_notice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        KeyUpEvent, Keystroke, Modifiers, MouseButton, TestAppContext, VisualTestContext, point,
        size,
    };

    fn temp_prefs(name: &str) -> Prefs {
        let dir = std::env::temp_dir().join(format!("kizuna-shell-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Prefs::at(dir)
    }

    /// Slice 3.3: a rail order saved by an older build (beside the device's
    /// state) moves into the account's folder once, so it's wiped with it.
    #[test]
    fn an_old_rail_order_moves_to_the_account() {
        let prefs = temp_prefs("rail-move");
        let order = RailOrder {
            ids: vec!["b".into(), "a".into()],
        };
        prefs.save(ORDER_KEY, &order).expect("old place");
        assert_eq!(rail_order(&prefs), Some(order.clone()));
        assert_eq!(
            prefs.load::<RailOrder>(ORDER_KEY),
            None,
            "the old file goes"
        );
        assert_eq!(
            prefs.account().load::<RailOrder>(ORDER_KEY),
            Some(order.clone())
        );
        assert_eq!(rail_order(&prefs), Some(order), "and reads from there");
        prefs.forget_account().expect("wiped");
        assert_eq!(rail_order(&prefs), None);
        let _ = std::fs::remove_dir_all(prefs.dir());
    }

    fn open(
        cx: &mut TestAppContext,
        width: f32,
        prefs: Option<Prefs>,
    ) -> (Entity<ShellView>, &mut VisualTestContext) {
        // Panes snap open and shut: these tests check where they end up.
        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(true);
        });
        reopen(cx, width, prefs)
    }

    /// Another window in the same app (as after a restart).
    fn reopen(
        cx: &mut TestAppContext,
        width: f32,
        prefs: Option<Prefs>,
    ) -> (Entity<ShellView>, &mut VisualTestContext) {
        let (view, cx) = cx.add_window_view(move |window, cx| ShellView::new(prefs, window, cx));
        cx.simulate_resize(size(px(width), px(800.0)));
        cx.update(|window, cx| {
            let root = view.read(cx).root_focus().clone();
            window.focus(&root, cx);
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn focused(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        cx.update(|window, cx| view.read(cx).focused_name(window, cx))
            .unwrap_or_else(|| "nothing".into())
    }

    fn key(view: &Entity<ShellView>, cx: &mut VisualTestContext, keys: &str) -> String {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        focused(view, cx)
    }

    fn region(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        cx.update(|window, cx| view.read(cx).current_region(window, cx))
            .unwrap_or("none")
            .to_owned()
    }

    /// Enter / Space click on key-up, so send both halves.
    fn activate(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }

    fn tab_to(view: &Entity<ShellView>, cx: &mut VisualTestContext, name: &str) {
        for _ in 0..40 {
            if key(view, cx, "tab") == name {
                return;
            }
        }
        panic!("never reached {name}");
    }

    fn sizes(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> PaneSizes {
        view.read_with(cx, |v, _| v.sizes())
    }

    fn width(cx: &mut VisualTestContext, selector: &'static str) -> Option<f32> {
        cx.debug_bounds(selector).map(|b| f32::from(b.size.width))
    }

    #[gpui::test]
    fn f6_cycles_the_panes_of_the_real_shell(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0, None);
        let walk = |view: &Entity<ShellView>, cx: &mut VisualTestContext, k: &str| {
            let name = key(view, cx, k);
            (region(view, cx), name)
        };
        let s = |r: &str, n: &str| (r.to_owned(), n.to_owned());
        assert_eq!(walk(&view, cx, "f6"), s(WORKSPACES, "workspace:Kizuna"));
        assert_eq!(walk(&view, cx, "f6"), s(SIDEBAR, "channel:design"));
        assert_eq!(
            walk(&view, cx, "f6"),
            s(MESSAGES, "messages"),
            "the list, not the header"
        );
        assert_eq!(walk(&view, cx, "f6"), s(COMPOSER, "composer"));
        // The right panel is closed: skipped.
        assert_eq!(walk(&view, cx, "f6"), s(WORKSPACES, "workspace:Kizuna"));
        assert_eq!(walk(&view, cx, "shift-f6"), s(COMPOSER, "composer"));

        // Each pane remembers where focus was.
        assert_eq!(walk(&view, cx, "shift-f6"), s(MESSAGES, "messages"));
        assert_eq!(walk(&view, cx, "shift-f6"), s(SIDEBAR, "channel:design"));
        assert_eq!(key(&view, cx, "down"), "channel:ideas");
        assert_eq!(walk(&view, cx, "f6"), s(MESSAGES, "messages"));
        assert_eq!(walk(&view, cx, "shift-f6"), s(SIDEBAR, "channel:ideas"));

        // ⌘. opens the right panel and goes into it; F6 includes it.
        cx.simulate_keystrokes("secondary-.");
        cx.run_until_parked();
        assert!(sizes(&view, cx).right_open);
        assert_eq!(region(&view, cx), DETAILS);
        assert_eq!(focused(&view, cx), "button:Close details");
        assert_eq!(walk(&view, cx, "f6"), s(WORKSPACES, "workspace:Kizuna"));
        assert_eq!(
            walk(&view, cx, "shift-f6"),
            s(DETAILS, "button:Close details")
        );
        // Closing it with focus inside lands in the messages.
        activate(cx, "enter");
        assert!(!sizes(&view, cx).right_open);
        assert_eq!(region(&view, cx), MESSAGES);
    }

    #[gpui::test]
    fn the_sidebar_is_a_tree_that_collapses_and_opens_channels(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0, None);
        key(&view, cx, "f6");
        assert_eq!(key(&view, cx, "f6"), "channel:design");
        // Home: the first shortcut; ↓ walks every row.
        assert_eq!(key(&view, cx, "home"), "shortcut:Threads");
        assert_eq!(key(&view, cx, "down"), "shortcut:Inbox");
        assert_eq!(key(&view, cx, "down down"), "category:General");
        // ← collapses a category, → opens it again, → again enters it.
        assert_eq!(key(&view, cx, "left"), "category:General");
        assert_eq!(
            key(&view, cx, "down"),
            "category:Engineering",
            "skips hidden channels"
        );
        assert_eq!(key(&view, cx, "up right"), "category:General");
        assert_eq!(key(&view, cx, "right"), "channel:announcements");
        // ← on a channel goes to its category.
        assert_eq!(key(&view, cx, "left"), "category:General");
        // Typing jumps; Enter opens the channel in the main pane.
        assert_eq!(key(&view, cx, "r"), "channel:random");
        activate(cx, "enter");
        assert_eq!(
            view.read_with(cx, |v, _| v.route()),
            Route::Channel("random")
        );
        // The DM list: Enter opens the conversation.
        assert_eq!(key(&view, cx, "end"), "dm:Aiko Tanaka");
        activate(cx, "enter");
        assert_eq!(view.read_with(cx, |v, _| v.route()), Route::Dm("dm-aiko"));
        // Collapsing the category of the open channel keeps a tab stop.
        assert_eq!(key(&view, cx, "home"), "shortcut:Threads");
        activate(cx, "enter");
        assert_eq!(view.read_with(cx, |v, _| v.route()), Route::Threads);
    }

    #[gpui::test]
    fn workspaces_reorder_by_keyboard_and_drag_and_stay_put(cx: &mut TestAppContext) {
        let prefs = temp_prefs("order");
        {
            let (view, cx) = open(cx, 1200.0, Some(prefs.clone()));
            assert_eq!(key(&view, cx, "f6"), "workspace:Kizuna");
            assert_eq!(
                key(&view, cx, "alt-shift-down"),
                "workspace:Kizuna",
                "focus follows"
            );
            let names = view.read_with(cx, |v, _| v.workspace_names());
            assert_eq!(
                names[..2],
                [
                    SharedString::from("Design guild"),
                    SharedString::from("Kizuna")
                ]
            );
            // Drag the last one to the top.
            let from = cx.debug_bounds("workspace-3").expect("fourth").center();
            let to = cx.debug_bounds("workspace-0").expect("first").center();
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
            cx.run_until_parked();
            let names = view.read_with(cx, |v, _| v.workspace_names());
            assert_eq!(
                names,
                ["Book club", "Design guild", "Kizuna", "Open source"].map(SharedString::from)
            );
            cx.update(|window, _| window.remove_window());
            cx.run_until_parked();
        }
        let (view, cx) = reopen(cx, 1200.0, Some(prefs.clone()));
        assert_eq!(
            view.read_with(cx, |v, _| v.workspace_names())[0],
            "Book club",
            "the order is saved"
        );
        let _ = std::fs::remove_dir_all(prefs.dir());
    }

    #[gpui::test]
    fn compact_windows_hide_the_sidebar_until_asked(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 500.0, None);
        assert!(width(cx, "sidebar").is_none(), "behind the rail");
        assert_eq!(key(&view, cx, "f6"), "workspace:Kizuna");
        assert_eq!(
            key(&view, cx, "f6"),
            "messages",
            "the hidden sidebar is skipped"
        );
        assert_eq!(key(&view, cx, "f6"), "composer");

        // ⌘⇧D opens it over the main pane and goes into it; Esc closes it.
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.sidebar_peek()));
        assert_eq!(region(&view, cx), SIDEBAR);
        let main = cx.debug_bounds("main").expect("main");
        let sidebar = cx.debug_bounds("sidebar").expect("sidebar shows");
        assert!(
            sidebar.left() < main.right() && sidebar.right() > main.left(),
            "over the main pane"
        );
        assert_eq!(
            sizes(&view, cx),
            PaneSizes::default(),
            "peeking is not a saved choice"
        );
        key(&view, cx, "escape");
        assert!(!view.read_with(cx, |v, _| v.sidebar_peek()));
        assert_eq!(region(&view, cx), MESSAGES);

        // The header's Channels button does the same.
        tab_to(&view, cx, "button:Channels");
        activate(cx, "enter");
        assert!(view.read_with(cx, |v, _| v.sidebar_peek()));
        // The right panel opens full width.
        cx.simulate_keystrokes("secondary-.");
        cx.run_until_parked();
        assert_eq!(
            width(cx, "details"),
            Some(500.0 - 2.0),
            "full width, less its floating surface's border"
        );
    }

    #[gpui::test]
    fn splitters_resize_by_keyboard_and_the_sidebar_collapses_with_enter(cx: &mut TestAppContext) {
        // Wide enough for the widest sidebar and the panel side by side.
        let (view, cx) = open(cx, 1400.0, None);
        tab_to(&view, cx, "splitter:Sidebar");
        key(&view, cx, "right");
        assert_eq!(sizes(&view, cx).sidebar, layout::SIDEBAR + shell::STEP);
        assert_eq!(width(cx, "sidebar"), Some(layout::SIDEBAR + shell::STEP));
        key(&view, cx, "left");
        key(&view, cx, "left");
        assert_eq!(sizes(&view, cx).sidebar, layout::SIDEBAR - shell::STEP);
        key(&view, cx, "home");
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MIN);
        key(&view, cx, "end");
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MAX);

        // Enter collapses it; the splitter stays (and keeps focus) to bring
        // it back, at the width it had.
        activate(cx, "enter");
        assert!(sizes(&view, cx).sidebar_collapsed);
        assert!(width(cx, "sidebar").is_none());
        assert_eq!(focused(&view, cx), "splitter:Sidebar");
        activate(cx, "enter");
        assert!(!sizes(&view, cx).sidebar_collapsed);
        assert_eq!(width(cx, "sidebar"), Some(SIDEBAR_MAX));
        // ⌘⇧D collapses and restores too.
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        assert!(width(cx, "sidebar").is_none());
        cx.simulate_keystrokes("secondary-shift-d");
        cx.run_until_parked();
        assert_eq!(width(cx, "sidebar"), Some(SIDEBAR_MAX));

        // The right panel's splitter is on its left edge: ← widens it.
        cx.simulate_keystrokes("secondary-.");
        cx.run_until_parked();
        tab_to(&view, cx, "splitter:Details");
        key(&view, cx, "left");
        assert_eq!(sizes(&view, cx).right, layout::PANEL + shell::STEP);
        key(&view, cx, "end");
        assert_eq!(
            sizes(&view, cx).right,
            PANEL_MIN,
            "End: the splitter's far end"
        );
        activate(cx, "enter");
        assert!(sizes(&view, cx).right_open, "the panel isn't collapsible");
    }

    #[gpui::test]
    fn dragging_a_splitter_resizes_and_snaps_the_sidebar_shut(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0, None);
        let grab = |cx: &mut VisualTestContext| {
            cx.debug_bounds("sidebar-splitter")
                .expect("splitter")
                .center()
        };
        let drag = |cx: &mut VisualTestContext, dx: f32| {
            let from = grab(cx);
            let to = point(from.x + px(dx), from.y);
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
            cx.run_until_parked();
        };
        drag(cx, 40.0);
        assert_eq!(sizes(&view, cx).sidebar, layout::SIDEBAR + 40.0);
        assert_eq!(width(cx, "sidebar"), Some(layout::SIDEBAR + 40.0));
        drag(cx, 500.0);
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MAX, "held to its range");
        drag(cx, -300.0);
        assert!(sizes(&view, cx).sidebar_collapsed, "dragged shut");
        assert!(width(cx, "sidebar").is_none());
        drag(cx, 150.0);
        assert!(!sizes(&view, cx).sidebar_collapsed, "dragged back out");
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MIN);
    }

    #[gpui::test]
    fn the_main_pane_stays_readable_at_every_width(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1400.0, None);
        view.update(cx, |v, cx| {
            v.change(cx, |s| {
                s.sidebar = SIDEBAR_MAX;
                s.right = PANEL_MAX;
                s.right_open = true;
            });
        });
        for w in [1400.0, 1250.0, 1150.0, 1050.0, 950.0, 900.0, 800.0, 700.0] {
            cx.simulate_resize(size(px(w), px(800.0)));
            cx.run_until_parked();
            let main = width(cx, "main").expect("main");
            // Medium windows can't always fit 480 beside the narrowest
            // sidebar: then the main pane gets everything else.
            let best = (w - layout::RAIL - shell::LINE - SIDEBAR_MIN).min(layout::MAIN_MIN);
            assert!(main >= best - 0.5, "{w} px window: main pane {main}");
            let details = cx.debug_bounds("details").expect("panel shows");
            assert!(
                details.right() <= px(w + 0.5),
                "{w} px: panel inside the window"
            );
        }
        // The chosen sizes never change by themselves.
        assert_eq!(sizes(&view, cx).sidebar, SIDEBAR_MAX);
        assert_eq!(sizes(&view, cx).right, PANEL_MAX);
    }

    #[gpui::test]
    fn sizes_are_restored_after_a_restart(cx: &mut TestAppContext) {
        let prefs = temp_prefs("restart");
        {
            let (view, cx) = open(cx, 1200.0, Some(prefs.clone()));
            tab_to(&view, cx, "splitter:Sidebar");
            key(&view, cx, "home");
            key(&view, cx, "right");
            cx.simulate_keystrokes("secondary-.");
            cx.run_until_parked();
            tab_to(&view, cx, "splitter:Details");
            key(&view, cx, "left");
            // Saved shortly after, not on every step.
            assert_eq!(prefs.load::<PaneSizes>(SIZES_KEY), None);
            cx.executor().advance_clock(SAVE_DELAY);
            cx.run_until_parked();
            assert_eq!(prefs.load::<PaneSizes>(SIZES_KEY), Some(sizes(&view, cx)));
            cx.update(|window, _| window.remove_window());
            cx.run_until_parked();
        }
        // A new window (as after a restart) reads them back.
        let (view, cx) = reopen(cx, 1200.0, Some(prefs.clone()));
        let restored = sizes(&view, cx);
        assert_eq!(restored.sidebar, SIDEBAR_MIN + shell::STEP);
        assert_eq!(restored.right, layout::PANEL + shell::STEP);
        assert!(restored.right_open);
        assert_eq!(width(cx, "sidebar"), Some(SIDEBAR_MIN + shell::STEP));
        assert_eq!(width(cx, "details"), Some(layout::PANEL + shell::STEP));
        let _ = std::fs::remove_dir_all(prefs.dir());
    }

    /// One frame drawn after `ms` milliseconds.
    fn frame_after(cx: &mut VisualTestContext, ms: u64) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    #[gpui::test]
    fn panes_open_and_close_on_a_spring(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, 1200.0, None);
        cx.update(|_, cx| cx.set_reduce_motion(false));
        let main = |cx: &mut VisualTestContext| width(cx, "main").unwrap();
        let start = main(cx);
        let sidebar = width(cx, "sidebar").unwrap();

        // Hiding: the main pane widens over a few frames, not at once…
        view.update_in(cx, |v, window, cx| v.toggle_sidebar(window, cx));
        frame_after(cx, 0);
        frame_after(cx, 60);
        let early = main(cx);
        assert!(
            early > start && early < start + sidebar,
            "after 60 ms: {early}"
        );
        frame_after(cx, 60);
        let later = main(cx);
        assert!(later > early, "after 120 ms: {later}");
        // …and once the spring settles the sidebar is gone.
        frame_after(cx, 1500);
        frame_after(cx, 16);
        assert_eq!(width(cx, "sidebar"), None);
        assert!((main(cx) - (start + sidebar)).abs() < 0.5, "{}", main(cx));

        // Showing again ends where it started.
        view.update_in(cx, |v, window, cx| v.toggle_sidebar(window, cx));
        frame_after(cx, 0);
        frame_after(cx, 60);
        assert!(main(cx) < start + sidebar && main(cx) > start);
        frame_after(cx, 1500);
        frame_after(cx, 16);
        assert!((main(cx) - start).abs() < 0.5, "{}", main(cx));

        // Under reduce motion it snaps.
        cx.update(|_, cx| cx.set_reduce_motion(true));
        view.update_in(cx, |v, window, cx| v.toggle_sidebar(window, cx));
        frame_after(cx, 0);
        assert!((main(cx) - (start + sidebar)).abs() < 0.5);
    }
}
