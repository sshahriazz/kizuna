//! The sidebar (docs/04 §9.5 "Sidebar"): the open workspace's name, the search field trigger
//! (S15: it opens the search overlay, ⌘F), the Inbox, Threads, Saved and Browse channels
//! shortcuts, its channels as a tree, the Direct messages section with the person's DMs (S8;
//! its + starts a new message; more load as the list nears its end), and who is signed in (the account strip, S11's
//! [`AccountStrip`], a cached view of its own). A navigation landmark named "Sidebar"; its rows
//! are one roving list (one Tab stop, ↑ ↓, type-ahead) whose active item is the open channel or
//! DM, so Tab and F6 land there, even while the sidebar is hidden ([`Sidebar::entry`]).
//!
//! It redraws when its channel list's or DM list's model, the workspace's name, the account or
//! the place open changes; never for the connection.
//!
//! Channels (S14): a category's header collapses it (synced, the layout's); the person's
//! sections (Starred and their own) come first; the workspace menu creates channels and
//! categories and opens the browser. A channel's, a section's or a category's menu opens on
//! right-click or Shift+F10 on its row (`kizuna_feature_channels::row_menu`).
//!
//! Channel rows show their marks (§9.5 "Channel row states": unread weight, mention badge,
//! muted with `bell-off`); a timed mute ending moves them on ([`marks`]).
//!
//! The rows are one virtual tree ([`tree`], G146): only those on screen are laid out, and only
//! those near the screen are built, however many channels and DMs there are.

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, ListAlignment, ListState, Pixels,
    StyleRefinement, Subscription, px,
};
use kizuna_client_view::ChannelListModel;
use kizuna_client_view::dms::{DmListArgs, DmListModel};
use kizuna_client_view::threads::ThreadsBadgeModel;
use kizuna_feature_channels::ChannelDialogs;
use kizuna_feature_people::{AccountStrip, PeopleHost};
use kizuna_feature_workspaces::SidebarHead;
use kizuna_session::{Feed, Intent, Observed, Session, Topic, observe_topic, rendered};
use kizuna_ui_kit::OpenContextMenu;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::form::{TriggerPlace, field_trigger};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::Menu;
use kizuna_ui_kit::overlay::{Dialog, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::list_scrollbar;

use super::names;
use super::nav::{Nav, Place};

mod dip;
mod dm_pages;
mod marks;
mod menus;
mod tree;

/// The shortcuts above the channels, in order.
const SHORTCUTS: [(Place, Icon); 4] = [
    (Place::Inbox, Icon::Inbox),
    (Place::Threads, Icon::Threads),
    (Place::Saved, Icon::Bookmark),
    (Place::BrowseChannels, Icon::Hash),
];

pub struct Sidebar {
    session: Entity<Session>,
    nav: Entity<Nav>,
    container: FocusHandle,
    retry: FocusHandle,
    /// The DM list's Try again (outside the tree, after it).
    dm_retry: FocusHandle,
    /// The search field trigger's Tab stop.
    search: FocusHandle,
    /// The account strip: your presence, the presence picker, your status.
    strip: Entity<AccountStrip>,
    channels: Option<Feed<ChannelListModel>>,
    dms: Feed<DmListModel>,
    /// The Threads shortcut's count (G56).
    threads: Feed<ThreadsBadgeModel>,
    /// The head: the workspace's name, the workspace menu's button (S12).
    head: Entity<SidebarHead>,
    workspace_name: Option<String>,
    /// The signed-in person: their id and name (the account strip shows while someone is).
    account: Option<(String, String)>,
    place: Option<Place>,
    rows: RovingList,
    /// What the rows were last labelled from (the lists' builds, the place open), and the open
    /// place's row then.
    labelled: Option<(Option<u64>, u64, Option<Place>)>,
    open: Option<usize>,
    /// The Inbox shortcut's count: unread notifications (S10).
    inbox: u32,
    /// Its icon, which dips as a mention or a reply comes ([`dip`]).
    dip: dip::Dip,
    /// The channel dialogs (S14): the row menus' actions, the workspace menu's.
    dialogs: Entity<ChannelDialogs>,
    /// A row's menu while open.
    menu: Slot<Menu>,
    /// The notification settings (the workspace menu's, a channel row's Notifications).
    dialog: Slot<Dialog>,
    /// Each channel row's bounds: Shift+F10 opens a row's menu under that row (G148: not the
    /// row that had focus when the sidebar last drew).
    row_bounds: Vec<TriggerBounds>,
    /// The rows, as GPUI lays them out (only those on screen, [`tree`]).
    list: ListState,
    /// Each item's focus handle as the list was last told ([`tree`]).
    registered: Vec<Option<FocusHandle>>,
    /// The list's width when its rows were last given heights ([`tree`]), and whether a check
    /// after this layout is on its way.
    hinted_width: Option<Pixels>,
    hint_check: bool,
    /// The channel row whose menu Shift+F10 asked for, opening once it is on screen, and the
    /// layouts it has waited ([`Sidebar::menu_by_key`]).
    menu_pending: Option<(usize, u8)>,
    /// The row focus was on when the sidebar last drew ([`Sidebar::render`]).
    focus_drawn: Option<usize>,
    /// When the first timed mute ends, and the task that wakes then ([`marks`]).
    mute_wake: kizuna_ui_kit::motion::WallWake,
    _head: Subscription,
    _nav: Subscription,
    _observed: [Observed; 3],
}

fn channels(sidebar: &mut Sidebar) -> &mut Feed<ChannelListModel> {
    match &mut sidebar.channels {
        Some(feed) => feed,
        None => unreachable!("only observed while there is a list"),
    }
}

fn dms(sidebar: &mut Sidebar) -> &mut Feed<DmListModel> {
    &mut sidebar.dms
}

fn threads(sidebar: &mut Sidebar) -> &mut Feed<ThreadsBadgeModel> {
    &mut sidebar.threads
}

fn rows_of(sidebar: &mut Sidebar) -> &mut RovingList {
    &mut sidebar.rows
}

impl Sidebar {
    /// A workspace made or joined here opened: focus goes to the head (G134).
    pub(super) fn arrived(&mut self, cx: &mut Context<Self>) {
        self.head.update(cx, |head, cx| head.arrive(cx));
    }

    pub fn new(
        session: Entity<Session>,
        nav: Entity<Nav>,
        container: FocusHandle,
        people: Entity<PeopleHost>,
        dialogs: Entity<ChannelDialogs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let strip = {
            let session = session.clone();
            cx.new(|cx| AccountStrip::new(session, people, cx))
        };
        let observing = cx.observe(&nav, |sidebar: &mut Self, _, cx| sidebar.follow(cx));
        let observed = [
            observe_topic(&session, Topic::Workspaces, cx, |s: &mut Self, _, cx| {
                s.names(cx);
            }),
            observe_topic(&session, Topic::Account, cx, |s: &mut Self, _, cx| {
                s.names(cx);
            }),
            observe_topic(&session, Topic::Inbox, cx, |s: &mut Self, _, cx| {
                s.count(cx);
                s.arrived_in_inbox(cx);
            }),
        ];
        kizuna_feature_dms::want_dms(&session, cx);
        let dm_args = DmListArgs {
            window: tree::window_for(&(0..0), 0, usize::MAX),
            found: None,
            now: kizuna_feature_messaging::Clock::current(cx).minute(),
        };
        let dm_list = Feed::new(&session, dm_args, dms, cx);
        let thread_badge = Feed::new(&session, (), threads, cx);
        let workspace = nav.read(cx).workspace();
        let head = {
            let session = session.clone();
            cx.new(|cx| SidebarHead::new(session, workspace, cx))
        };
        let asked = cx.subscribe_in(&head, window, |s: &mut Self, _, event, window, cx| {
            s.head_asked(*event, window, cx);
        });
        let list = ListState::new(0, ListAlignment::Top, cx.theme().layout.list_overdraw);
        // The wheel near the end loads more DMs.
        let me = cx.entity().downgrade();
        list.set_scroll_handler(move |event, _, cx| {
            let seen = event.visible_range.clone();
            let _ = me.update(cx, |sidebar, cx| sidebar.scrolled(&seen, cx));
        });
        let mut sidebar = Self {
            menu: Slot::new(&container),
            dialog: Slot::new(&container),
            row_bounds: Vec::new(),
            list,
            registered: Vec::new(),
            hinted_width: None,
            hint_check: false,
            menu_pending: None,
            focus_drawn: None,
            mute_wake: kizuna_ui_kit::motion::WallWake::new(),
            dialogs,
            _head: asked,
            head,
            session,
            nav,
            container,
            retry: cx.focus_handle().tab_stop(true),
            dm_retry: cx.focus_handle().tab_stop(true),
            search: cx.focus_handle().tab_stop(true),
            strip,
            channels: None,
            dms: dm_list,
            threads: thread_badge,
            workspace_name: None,
            account: None,
            place: None,
            rows: RovingList::new(Vec::new(), false, cx),
            labelled: None,
            open: None,
            inbox: 0,
            dip: dip::Dip::new(window, cx),
            _nav: observing,
            _observed: observed,
        };
        sidebar.follow(cx);
        sidebar.names(cx);
        sidebar.count(cx);
        // What came before this window isn't new.
        sidebar.arrived_in_inbox(cx);
        sidebar
    }

    /// The Inbox shortcut's count, redrawn only when it changes.
    fn count(&mut self, cx: &mut Context<Self>) {
        let unread = self
            .session
            .read(cx)
            .engine()
            .notifications()
            .inbox_unread_count(None);
        if unread != self.inbox {
            self.inbox = unread;
            cx.notify();
        }
    }

    /// The workspace or place changed.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let (workspace, place) = {
            let nav = self.nav.read(cx);
            (nav.workspace(), nav.place())
        };
        self.head
            .update(cx, |head, cx| head.set_workspace(workspace, cx));
        if let Some(workspace) = workspace {
            // The same workspace keeps its rows' window (the scroll); another starts at the top.
            let window = self
                .channels
                .as_ref()
                .map(|f| f.memo().args())
                .filter(|args| args.workspace == workspace)
                .map_or(tree::window_for(&(0..0), 0, usize::MAX), |args| args.window);
            let args = marks::args(workspace, window, cx);
            match &mut self.channels {
                Some(feed) => feed.set_args(args, channels, cx),
                None => self.channels = Some(Feed::new(&self.session, args, channels, cx)),
            }
        }
        self.names(cx);
        if self.place != place {
            self.place = place;
            cx.notify();
        }
    }

    /// The workspace's name and the account, redrawn only when they change.
    fn names(&mut self, cx: &mut Context<Self>) {
        let workspace = self.nav.read(cx).workspace();
        let (workspace_name, account) = {
            let s = self.session.read(cx);
            let workspace_name = workspace
                .and_then(|id| s.workspaces().get(id))
                .map(|w| w.name.clone());
            let account = s
                .account()
                .map(|a| (a.principal.id.to_string(), a.principal.display_name.clone()));
            (workspace_name, account)
        };
        if (&workspace_name, &account) != (&self.workspace_name, &self.account) {
            self.workspace_name = workspace_name;
            self.account = account;
            cx.notify();
        }
    }

    /// Where F6 lands in the sidebar when focus wasn't there before: the open place's row (or
    /// the list's active row). The shell sets it as the region's entry each time it draws, so
    /// a hidden sidebar (collapsed, or a compact window's) opens with focus on that row.
    pub fn entry(&mut self, cx: &mut Context<Self>) -> Option<FocusHandle> {
        self.relabel(cx);
        if self.rows.is_empty() {
            return None;
        }
        Some(
            self.rows
                .handle(self.open.unwrap_or_else(|| self.rows.active())),
        )
    }

    /// The account strip (tests).
    pub const fn strip(&self) -> &Entity<AccountStrip> {
        &self.strip
    }

    /// Opens `place` (a row was pressed).
    pub fn open(&mut self, place: Place, cx: &mut Context<Self>) {
        self.nav.update(cx, |nav, cx| nav.open(place, cx));
    }

    /// Retry on a list that failed to load.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if let Some(workspace) = self.nav.read(cx).workspace() {
            self.session.update(cx, |s, cx| {
                s.handle(Intent::FetchChannels { workspace }, cx);
            });
        }
    }

    /// Try again on the DM list that failed to load.
    pub fn retry_dms(&mut self, cx: &mut Context<Self>) {
        kizuna_feature_dms::retry_dms(&self.session, cx);
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::SIDEBAR_VIEW, cx);
        self.rows.sync(window);
        self.relabel(cx);
        // Focus came to a row (F6 or Tab into the sidebar lands on the open row wherever the
        // wheel left the list; the keys move it): that row is scrolled into view. The wheel
        // moves no focus, so it scrolls freely.
        let focused = self.rows.focused(window);
        if focused != self.focus_drawn {
            self.focus_drawn = focused;
            if let Some(row) = focused {
                self.reveal(row);
            }
        }
        // The rows around where the list is now (a jump, End, the scrollbar dragged far) are
        // built before it lays out, so no frame draws blanks; after the layout it is checked
        // again ([`tree`]).
        self.follow_scroll(cx);
        self.relabel(cx);
        self.follow_mutes(cx);
        // The open place's row is the list's Tab stop, unless focus is in the list already.
        if self.rows.focused(window).is_none()
            && let Some(open) = self.open
        {
            self.rows.select(open);
        }
        let theme = cx.theme().clone();
        let s = &theme.space;
        let rows = gpui::list(
            self.list.clone(),
            cx.processor(|sidebar: &mut Self, place, window, cx| sidebar.item(place, window, cx)),
        )
        .size_full();
        // One tree: the shortcuts, the channels (with their note) and the DMs; the DMs' note
        // follows it.
        let tree = focus::roving(
            div()
                .id("sidebar-channels")
                .role(Role::Tree)
                .aria_label(SharedString::new_static(names::SIDEBAR_TREE))
                .relative()
                .flex_1()
                .min_h_0(),
            Axis::Vertical,
            rows_of,
            Self::moved,
            cx,
        )
        .on_action(cx.listener(|s, _: &OpenContextMenu, window, cx| {
            s.menu_by_key(window, cx);
        }))
        .child(rows)
        .child(list_scrollbar("sidebar-scrollbar", &self.list));
        div()
            .id(names::SIDEBAR)
            .track_focus(&self.container)
            .role(Role::Navigation)
            .aria_label(SharedString::new_static(names::SIDEBAR_LABEL))
            .size_full()
            .flex()
            .flex_col()
            .child(self.head.clone())
            .child(
                // `space-2` above the shortcuts (the list's own top padding).
                div().flex_none().px(s.sidebar_inset).pt(s.s2).child(
                    field_trigger("sidebar-search", kizuna_client_view::search::words::SEARCH)
                        .place(TriggerPlace::Sidebar)
                        .shortcut(kizuna_feature_search::names::SEARCH)
                        .focusable(&self.search)
                        .on_click(|_, window, cx| {
                            window.dispatch_action(
                                Box::new(kizuna_feature_search::SearchMessages),
                                cx,
                            );
                        }),
                ),
            )
            .child(tree)
            .children(self.dm_note(cx).map(|note| div().flex_none().child(note)))
            .children(self.account.is_some().then(|| {
                // A cached view is laid out from its style alone: at the height the strip
                // measured, drawn uncached until it has one.
                let height = self.strip.read(cx).height();
                if height > px(0.) {
                    a11y::cached(
                        self.strip.clone(),
                        StyleRefinement::default().flex_none().w_full().h(height),
                        window,
                    )
                } else {
                    div()
                        .flex_none()
                        .w_full()
                        .child(self.strip.clone())
                        .into_any_element()
                }
            }))
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
