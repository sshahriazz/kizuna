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
//! The Direct messages tile counts the unread DMs (S8, docs/04 §9.5).
//!
//! Not yet: workspaces' unread pills and mention badges (read state), workspace pictures,
//! reordering.

use gpui::{Context, Entity, EventEmitter, FocusHandle, Subscription};
use kizuna_client_view::RailModel;
use kizuna_client_view::dms::DmBadgeModel;
use kizuna_client_view::shell::{RailArgs, rail};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::avatar::{Person, TileKind, rail_separator, rail_tile};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{Icon, IconColor, IconSize, icon};
use kizuna_ui_kit::list_item::{RailPillKind, rail_pill};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::SizeClass;
use kizuna_ui_kit::scroll::scroll_area;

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
    _nav: Subscription,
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

/// What the model is built for: no workspace is open while a rail place is.
fn args_of(nav: &Nav) -> RailArgs {
    RailArgs {
        open: nav.workspace().filter(|_| fixed_of(nav).is_none()),
    }
}

impl Rail {
    pub fn new(
        session: Entity<Session>,
        nav: Entity<Nav>,
        container: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let (args, place) = {
            let nav = nav.read(cx);
            (args_of(nav), fixed_of(nav))
        };
        let model = Feed::new(&session, args, feed, cx);
        let dms = Feed::new(&session, (), dm_badge, cx);
        let observing = cx.observe(&nav, |rail: &mut Self, nav, cx| {
            let (args, place) = {
                let nav = nav.read(cx);
                (args_of(nav), fixed_of(nav))
            };
            rail.model.set_args(args, feed, cx);
            if rail.place != place {
                rail.place = place;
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
            _nav: observing,
        };
        rail.relabel(cx);
        rail
    }

    /// Whether the sidebar shows over the main pane (the shell's, as it changes).
    pub fn set_peek(&mut self, peek: bool, cx: &mut Context<Self>) {
        if self.peek != peek {
            self.peek = peek;
            cx.notify();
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
        self.relabel(cx);
        self.tiles.sync(window);
        let theme = cx.theme().clone();
        let (s, l) = (&theme.space, &theme.layout);
        let model = self.model.model().clone();
        let count = model.workspaces.iter().count();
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
        for (i, workspace) in model.workspaces.iter() {
            let id = workspace.id;
            let person = Person::new(&id.to_string(), workspace.name.clone());
            let open = workspace.selected;
            let tile = rail_tile(("rail-workspace", i), TileKind::Workspace(person))
                .selected(open)
                .when(open && in_compact, |tile| tile.expanded(self.peek))
                .focusable(&self.tiles.handle(i + 1))
                .on_click(cx.listener(move |rail, _, window, cx| {
                    if open && compact(window, cx) {
                        cx.emit(RailEvent::ToggleSidebar);
                    } else {
                        rail.nav.update(cx, |nav, cx| nav.open_workspace(id, cx));
                    }
                }));
            column = column.child(slot(
                tile,
                workspace.selected.then_some(RailPillKind::Active),
            ));
        }
        if model.loading && count == 0 {
            column = column.child(
                div()
                    .id("rail-loading")
                    .role(Role::Status)
                    .aria_label(rail::LOADING)
                    .child(
                        icon(Icon::Loader)
                            .icon_size(IconSize::Md)
                            .color(IconColor::Muted)
                            .waiting(true),
                    ),
            );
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
            div().id("rail-tiles").size_full(),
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
            .bg(theme.colors.bg_rail)
            .child(list.child(scroll_area("rail-scroll").child(column)))
    }
}
