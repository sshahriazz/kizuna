//! The workspace rail (docs/04 §9.5 "Workspace rail"): Direct messages, a separator, the
//! person's workspaces in their order, then Create a workspace and Discover communities (the
//! sample's names). One Tab stop, ↑ ↓ between the tiles; the open one carries the accent pill.
//! A navigation landmark named "Workspaces". It redraws only when its model or what it shows as
//! selected changes.
//!
//! In a compact window the sidebar is hidden until asked for, so pressing the open workspace's
//! tile shows or hides it over the main pane (heard as expanded or collapsed); elsewhere that
//! press does nothing.
//!
//! The Direct messages tile counts the unread DMs (S8, docs/04 §9.5). A workspace with
//! something unread carries the short unread pill (the open one keeps the accent pill), and its
//! mentions show as the tile's badge, fading in and out (rows 48–49); a timed mute ending
//! brings its workspace's pill back at that minute.
//!
//! While the sidebar is hidden (collapsed, or a compact window's), your avatar sits at the foot
//! of the rail (§9.5 "Account strip"): `kizuna_feature_people::AccountStrip` drawn
//! [`AccountStrip::on_rail`], a cached region of its own, with the same presence picker.
//!
//! A workspace's tile shows its picture where it has one (G125), read like a file through the
//! session (`kizuna_feature_admin::IconSources`, made once per picture), its initials on its
//! chosen colour while it loads, if it fails, and where it has none.
//!
//! Not yet: G39's 16 hues (the colour takes the 8 of `Person::workspace`), reordering.

use std::collections::HashMap;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, StyleRefinement, Subscription, px,
};
use kizuna_client_view::RailModel;
use kizuna_client_view::dms::DmBadgeModel;
use kizuna_client_view::shell::{RailArgs, rail};
use kizuna_feature_messaging::Clock;
use kizuna_feature_people::{AccountStrip, PeopleHost};
use kizuna_session::{
    Feed, Intent, Observed, Session, Topic, WorkspaceId, observe_topic, rendered,
};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::avatar::{Person, TileKind, rail_separator, rail_tile};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{CountMotion, RailPillKind, rail_pill};
use kizuna_ui_kit::motion::WallWake;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::SizeClass;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::status::spinner;

use super::names;
use super::nav::{Nav, Place};

/// A tile that isn't a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fixed {
    DirectMessages,
    Add,
    Discover,
}

impl Fixed {
    const fn place(self) -> Place {
        match self {
            Self::DirectMessages => Place::DirectMessages,
            Self::Add => Place::NewWorkspace,
            Self::Discover => Place::Discover,
        }
    }

    const fn label(self) -> &'static str {
        self.place().title()
    }
}

/// What the rail asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailEvent {
    /// The open workspace's tile was pressed in a compact window: show or hide the sidebar.
    ToggleSidebar,
}

pub struct Rail {
    session: Entity<Session>,
    nav: Entity<Nav>,
    container: FocusHandle,
    model: Feed<RailModel>,
    /// The DM tile's count.
    dms: Feed<DmBadgeModel>,
    /// The rail place open (Direct messages, Discover, Add), if one is.
    place: Option<Fixed>,
    tiles: RovingList,
    retry: FocusHandle,
    /// The sidebar shows over the main pane (a compact window's): the open tile's state.
    peek: bool,
    /// Your avatar, for the rail's foot.
    account: Entity<AccountStrip>,
    /// The sidebar is hidden, so your avatar is at the rail's foot.
    account_shown: bool,
    /// Each workspace's badge motion, kept with it.
    badges: HashMap<WorkspaceId, CountMotion>,
    /// The workspaces' pictures (G125).
    icons: kizuna_feature_admin::IconSources,
    /// When the first timed mute ends, and the task that wakes then.
    mute_wake: WallWake,
    _nav: Subscription,
    /// A picture waiting for its link draws once it comes.
    _links: Observed,
}

impl EventEmitter<RailEvent> for Rail {}

/// Whether the window is compact: the sidebar shows only when asked for.
fn compact(window: &Window, cx: &App) -> bool {
    SizeClass::from_width(window.viewport_size().width, &cx.theme().layout) == SizeClass::Compact
}

fn feed(rail: &mut Rail) -> &mut Feed<RailModel> {
    &mut rail.model
}

fn dm_badge(rail: &mut Rail) -> &mut Feed<DmBadgeModel> {
    &mut rail.dms
}

fn tiles(rail: &mut Rail) -> &mut RovingList {
    &mut rail.tiles
}

/// The rail place `nav` shows, if any.
fn fixed_of(nav: &Nav) -> Option<Fixed> {
    [Fixed::DirectMessages, Fixed::Add, Fixed::Discover]
        .into_iter()
        .find(|f| nav.place() == Some(f.place()))
}

/// What the model is built for, now: no workspace is open while a rail place is.
fn args_of(nav: &Nav, cx: &App) -> RailArgs {
    RailArgs {
        open: nav.workspace().filter(|_| fixed_of(nav).is_none()),
        now: Clock::current(cx).minute(),
    }
}

impl Rail {
    pub fn new(
        session: Entity<Session>,
        nav: Entity<Nav>,
        container: FocusHandle,
        people: Entity<PeopleHost>,
        cx: &mut Context<Self>,
    ) -> Self {
        let account = {
            let session = session.clone();
            cx.new(|cx| AccountStrip::on_rail(session, people, cx))
        };
        let (args, place) = {
            let nav = nav.read(cx);
            (args_of(nav, cx), fixed_of(nav))
        };
        let model = Feed::new(&session, args, feed, cx);
        let dms = Feed::new(&session, args.now, dm_badge, cx);
        let observing = cx.observe(&nav, |rail: &mut Self, nav, cx| {
            let (args, place) = {
                let nav = nav.read(cx);
                (args_of(nav, cx), fixed_of(nav))
            };
            rail.model.set_args(args, feed, cx);
            if rail.place != place {
                rail.place = place;
                cx.notify();
            }
        });
        let links = observe_topic(&session, Topic::Downloads, cx, |rail: &mut Self, _, cx| {
            if rail.icons.link_came(&rail.session, cx) {
                cx.notify();
            }
        });
        let mut rail = Self {
            session,
            nav,
            container,
            model,
            dms,
            place,
            tiles: RovingList::new(Vec::new(), false, cx),
            retry: cx.focus_handle().tab_stop(true),
            peek: false,
            account,
            account_shown: false,
            badges: HashMap::new(),
            icons: kizuna_feature_admin::IconSources::default(),
            mute_wake: WallWake::new(),
            _nav: observing,
            _links: links,
        };
        rail.relabel(cx);
        rail
    }

    /// A timed mute ended: the tiles are built for this minute.
    fn minute_moved(&mut self, cx: &mut Context<Self>) {
        self.mute_wake.woke();
        let now = Clock::current(cx).minute();
        let mut args = *self.model.memo().args();
        args.now = now;
        self.model.set_args(args, feed, cx);
        self.dms.set_args(now, dm_badge, cx);
        cx.notify();
    }

    /// Whether the sidebar shows over the main pane (the shell's, as it changes).
    pub fn set_peek(&mut self, peek: bool, cx: &mut Context<Self>) {
        if self.peek != peek {
            self.peek = peek;
            cx.notify();
        }
    }

    /// Whether the sidebar is hidden, so your avatar shows at the rail's foot (the shell's, as
    /// it draws): whether that changed, so the shell draws the rail afresh this frame (a
    /// notify while the window draws would wait for its next frame).
    pub fn set_account_shown(&mut self, shown: bool) -> bool {
        let changed = self.account_shown != shown;
        self.account_shown = shown;
        changed
    }

    /// Your avatar at the rail's foot while the sidebar is hidden: a cached region at the
    /// height it measured, drawn uncached until it has one.
    fn account_foot(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        if !self.account_shown {
            return None;
        }
        let height = self.account.read(cx).height();
        Some(if height > px(0.) {
            a11y::cached(
                self.account.clone(),
                StyleRefinement::default().flex_none().w_full().h(height),
                window,
            )
        } else {
            div()
                .flex_none()
                .w_full()
                .child(self.account.clone())
                .into_any_element()
        })
    }

    /// The open tile's place in the roving list: the open workspace's, or the rail place's.
    fn open_tile(&self) -> Option<usize> {
        let model = self.model.model();
        let count = model.workspaces.iter().count();
        match self.place {
            Some(Fixed::DirectMessages) => Some(0),
            Some(Fixed::Add) => Some(count + 1),
            Some(Fixed::Discover) => Some(count + 2),
            None => model
                .workspaces
                .iter()
                .position(|(_, w)| w.selected)
                .map(|i| i + 1),
        }
    }

    /// The tiles' names, in order, for the roving list (and type-ahead).
    fn relabel(&mut self, cx: &mut Context<Self>) {
        let model = self.model.model();
        let mut labels = vec![SharedString::new_static(Fixed::DirectMessages.label())];
        labels.extend(
            model
                .workspaces
                .iter()
                .map(|(_, w)| SharedString::from(w.name.clone())),
        );
        labels.push(SharedString::new_static(Fixed::Add.label()));
        labels.push(SharedString::new_static(Fixed::Discover.label()));
        self.tiles.set_labels(labels, cx);
    }

    fn fixed_tile(&self, fixed: Fixed, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let kind = match fixed {
            Fixed::DirectMessages => TileKind::DirectMessages,
            Fixed::Add => TileKind::Add,
            Fixed::Discover => TileKind::Discover,
        };
        let selected = self.place == Some(fixed);
        let id = match fixed {
            Fixed::DirectMessages => "rail-dms",
            Fixed::Add => "rail-add",
            Fixed::Discover => "rail-discover",
        };
        let unread = match fixed {
            Fixed::DirectMessages => self.dms.model().unread,
            Fixed::Add | Fixed::Discover => 0,
        };
        let tile = rail_tile(id, kind)
            .label(fixed.label())
            .mentions(unread)
            .selected(selected)
            .focusable(&self.tiles.handle(index))
            .on_click(cx.listener(move |rail, _, _, cx| {
                rail.nav.update(cx, |nav, cx| nav.open(fixed.place(), cx));
            }));
        slot(tile, selected.then_some(RailPillKind::Active))
    }
}

/// A tile in its row, its pill on the rail's left edge, centred on it.
fn slot(tile: impl IntoElement, pill: Option<RailPillKind>) -> AnyElement {
    div()
        .relative()
        .w_full()
        .flex()
        .justify_center()
        .child(tile)
        .children(pill.map(|kind| {
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(rail_pill(kind))
        }))
        .into_any_element()
}

impl Render for Rail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::RAIL_VIEW, cx);
        // The DM tile's badge reads the same mutes: one wake for both.
        let ends = self.model.model().mute_ends_ms;
        let now_ms = Clock::current(cx).now_ms();
        self.mute_wake.follow(ends, now_ms, Self::minute_moved, cx);
        self.relabel(cx);
        self.tiles.sync(window);
        // Tab comes back to the open tile (the open workspace's, or the rail place's) while
        // focus is elsewhere (§11.3).
        if self.tiles.focused(window).is_none()
            && let Some(open) = self.open_tile()
        {
            self.tiles.select(open);
        }
        let theme = cx.theme().clone();
        let (s, l) = (&theme.space, &theme.layout);
        let model = self.model.model().clone();
        let count = model.workspaces.iter().count();
        self.badges.retain(|id, _| model.get(*id).is_some());
        self.icons
            .keep(model.workspaces.iter().filter_map(|(_, w)| w.icon));
        let in_compact = compact(window, cx);

        let mut column = div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .py(s.s3)
            .gap(s.rail_gap)
            .child(self.fixed_tile(Fixed::DirectMessages, 0, cx))
            .child(rail_separator(&theme));
        // The workspaces are a list (§11.3): each tile an option, the open one selected.
        let mut list = div()
            .id("rail-workspaces")
            .role(Role::ListBox)
            .aria_label(rail::REGION)
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .gap(s.rail_gap);
        for (i, workspace) in model.workspaces.iter() {
            let id = workspace.id;
            // Its chosen icon colour, else its ID's hue: the same face as its Overview preview.
            let mut person =
                Person::workspace(&id.to_string(), workspace.name.clone(), workspace.colour);
            if let Some(source) = workspace
                .icon
                .and_then(|icon| self.icons.get(icon, &self.session, cx))
            {
                person = person.picture(source);
            }
            let open = workspace.selected;
            let badge = self.badges.entry(id).or_default().clone();
            let tile = rail_tile(("rail-workspace", i), TileKind::Workspace(person))
                .option(i, count)
                .unread(workspace.unread)
                .mentions(workspace.mentions)
                .mentions_motion(&badge)
                .selected(open)
                .when(open && in_compact, |tile| {
                    tile.description(if self.peek {
                        rail::HIDES_SIDEBAR
                    } else {
                        rail::SHOWS_SIDEBAR
                    })
                })
                .focusable(&self.tiles.handle(i + 1))
                .on_click(cx.listener(move |rail, _, window, cx| {
                    if open && compact(window, cx) {
                        cx.emit(RailEvent::ToggleSidebar);
                    } else {
                        rail.nav.update(cx, |nav, cx| nav.open_workspace(id, cx));
                    }
                }));
            // The open one's accent pill; another's unread pill.
            let pill = if open {
                Some(RailPillKind::Active)
            } else {
                workspace.unread.then_some(RailPillKind::Unread)
            };
            list = list.child(slot(tile, pill));
        }
        if count > 0 {
            column = column.child(list);
        }
        if model.loading && count == 0 {
            // After `delay-pending`; the rail is too narrow for its words, which are its name
            // (§9.8 Spinner).
            column = column.child(spinner("rail-loading", rail::LOADING).narrow(true));
        }
        if let Some(failed) = &model.failed {
            let session = self.session.clone();
            column = column.child(
                icon_button("rail-retry", Icon::Refresh, format!("{failed}. Try again"))
                    .focusable(&self.retry)
                    .on_click(move |_, _, cx| {
                        session.update(cx, |s, cx| {
                            s.handle(Intent::RefreshWorkspaces, cx);
                        });
                    }),
            );
        }
        column = column
            .child(self.fixed_tile(Fixed::Add, count + 1, cx))
            .child(self.fixed_tile(Fixed::Discover, count + 2, cx));

        let list = focus::roving(
            div().id("rail-tiles").w_full().flex_1().min_h_0(),
            Axis::Vertical,
            tiles,
            |_, _, _, _| {},
            cx,
        );
        div()
            .id(names::RAIL)
            .debug_selector(|| names::RAIL.into())
            .track_focus(&self.container)
            .role(Role::Navigation)
            .aria_label(SharedString::from(model.a11y_label))
            .flex_none()
            .h_full()
            .w(l.rail)
            .flex()
            .flex_col()
            .bg(theme.colors.bg_rail)
            .child(list.child(scroll_area("rail-scroll").child(column)))
            .children(self.account_foot(window, cx))
    }
}
