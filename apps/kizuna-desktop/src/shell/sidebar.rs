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

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, MouseButton, MouseDownEvent, ScrollEvent,
    ScrollHandle, StyleRefinement, Subscription, px,
};
use kizuna_client_view::channel_list::ChannelListRow;
use kizuna_client_view::dms::{DmListArgs, DmListModel};
use kizuna_client_view::threads::ThreadsBadgeModel;
use kizuna_client_view::{ChannelListModel, Window as RowWindow};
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
use kizuna_ui_kit::scroll::scroll_area;

use super::nav::{Nav, Place};
use super::sidebar_rows::NoteOf;
use super::{names, sidebar_rows as rows};

mod dm_pages;
mod marks;
mod menus;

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
    /// The channel dialogs (S14): the row menus' actions, the workspace menu's.
    dialogs: Entity<ChannelDialogs>,
    /// A row's menu while open.
    menu: Slot<Menu>,
    /// The notification settings (the workspace menu's, a channel row's Notifications).
    dialog: Slot<Dialog>,
    /// Each tree row's bounds: Shift+F10 opens a row's menu under that row (G148: not the
    /// row that had focus when the sidebar last drew).
    row_bounds: Vec<TriggerBounds>,
    /// The rows' scroll, to load more DMs near its end.
    scroll: ScrollHandle,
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
            }),
        ];
        kizuna_feature_dms::want_dms(&session, cx);
        let dm_args = DmListArgs {
            window: RowWindow::top(RowWindow::MAX_ROWS),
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
        let mut sidebar = Self {
            menu: Slot::new(&container),
            dialog: Slot::new(&container),
            row_bounds: Vec::new(),
            scroll: ScrollHandle::new(),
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
            _nav: observing,
            _observed: observed,
        };
        sidebar.follow(cx);
        sidebar.names(cx);
        sidebar.count(cx);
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
            let args = marks::args(workspace, cx);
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

    /// The rows' names for the roving list (shortcuts, the list's rows, Direct messages and the
    /// DMs), and which is the open place's; only when a list or the place changed.
    fn relabel(&mut self, cx: &mut Context<Self>) {
        let key = (
            self.channels.as_ref().map(|f| f.memo().builds()),
            self.dms.memo().builds(),
            self.place,
        );
        if self.labelled == Some(key) {
            return;
        }
        self.labelled = Some(key);
        let mut labels: Vec<SharedString> = SHORTCUTS
            .iter()
            .map(|(place, _)| SharedString::new_static(place.title()))
            .collect();
        let mut open = SHORTCUTS.iter().position(|(p, _)| Some(*p) == self.place);
        if let Some(feed) = &self.channels {
            for (_, row) in feed.model().rows.iter() {
                match row {
                    ChannelListRow::Category(c) => labels.push(c.label.clone().into()),
                    ChannelListRow::Channel(c) => {
                        if self.place == Some(Place::Channel(c.id)) {
                            open = Some(labels.len());
                        }
                        labels.push(c.label.clone().into());
                    }
                }
            }
        }
        labels.push(SharedString::new_static(rows::DMS));
        for (_, row) in self.dms.model().rows.iter() {
            if self.place == Some(Place::Dm(row.channel)) {
                open = Some(labels.len());
            }
            labels.push(row.label.clone().into());
        }
        self.rows.set_labels(labels, cx);
        self.open = open;
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::SIDEBAR_VIEW, cx);
        self.rows.sync(window);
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
        let model = self.channels.as_ref().map(|f| f.model().clone());

        let mut list = div().flex().flex_col().gap(s.s0_5).py(s.s2);
        for (i, (place, glyph)) in SHORTCUTS.iter().enumerate() {
            let handle = self.rows.handle(i);
            let selected = self.place == Some(*place);
            let count = match place {
                Place::Inbox => Some(self.inbox),
                Place::Threads => Some(self.threads.model().unread),
                _ => None,
            };
            list = list.child(rows::shortcut(*place, *glyph, selected, count, &handle, cx));
        }
        let mut tree = div()
            .id("sidebar-channels")
            .role(Role::Tree)
            .aria_label(SharedString::new_static(names::CHANNELS))
            .flex()
            .flex_col()
            .gap(s.s0_5)
            .pt(s.s3);
        if let Some(model) = &model {
            if let Some(note) = &model.note {
                tree = tree.child(rows::note(note, NoteOf::Channels, &self.retry, cx));
            }
            for (i, row) in model.rows.iter() {
                let handle = self.rows.handle(SHORTCUTS.len() + i);
                let row = match row {
                    ChannelListRow::Category(c) => {
                        rows::category(c, i, model.may_create_channels, &handle, cx)
                    }
                    ChannelListRow::Channel(c) => {
                        let selected = self.place == Some(Place::Channel(c.id));
                        rows::channel(c, i, selected, &handle, cx)
                    }
                };
                if self.row_bounds.len() <= i {
                    self.row_bounds.resize_with(i + 1, TriggerBounds::new);
                }
                let bounds = self.row_bounds[i].track();
                tree = tree.child(
                    div()
                        .id(("sidebar-row-menu", i))
                        .relative()
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |s, e: &MouseDownEvent, window, cx| {
                                s.open_menu(i, Some(e.position), window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_action(cx.listener(move |s, _: &OpenContextMenu, window, cx| {
                            s.open_menu(i, None, window, cx);
                        }))
                        .child(row)
                        .child(bounds),
                );
            }
        }
        let dm_model = self.dms.model().clone();
        let dm_count = dm_model.rows.as_slice().len();
        let dm_header = self.rows.len().saturating_sub(dm_count + 1);
        tree = tree.child(rows::dm_header(&self.rows.handle(dm_header)));
        for (i, row) in dm_model.rows.iter() {
            let at = dm_header + 1 + i;
            if at >= self.rows.len() {
                break;
            }
            let channel = row.channel;
            let selected = self.place == Some(Place::Dm(channel));
            tree = tree.child(
                kizuna_feature_dms::sidebar_row(row, selected, &self.rows.handle(at)).on_click(
                    cx.listener(move |sidebar, _, _, cx| sidebar.open(Place::Dm(channel), cx)),
                ),
            );
        }
        // The DMs' note is no tree item: it follows the tree, under Direct messages (whose
        // rows it stands in for).
        let dm_note = dm_model
            .note
            .as_ref()
            .map(|note| rows::note(note, NoteOf::Dms, &self.dm_retry, cx));
        let scroller = focus::roving(
            div().id("sidebar-rows").flex_1().min_h_0(),
            Axis::Vertical,
            rows_of,
            Self::moved,
            cx,
        )
        .on_scroll(cx.listener(|s: &mut Self, _: &ScrollEvent, _, cx| s.scrolled(cx)));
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
            .child(
                scroller.child(
                    scroll_area("sidebar-scroll")
                        .track(&self.scroll)
                        .child(list.child(tree).children(dm_note)),
                ),
            )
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
