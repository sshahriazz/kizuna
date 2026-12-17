//! The shell (docs/04 §5, §9.5): the workspace rail, the sidebar, the main area (the connection
//! banner across its top, the channel header, the content), the right panel and the status bar.
//!
//! Each region is a cached view that redraws only when what it shows changes: it observes its
//! own topics through its model ([`kizuna_session::Feed`]), and where the window is through
//! [`Nav`]. The shell's own render only arranges them (`shell::arrange`, §5.1, at every window
//! size): it reads no topic, so a connection update redraws the status bar alone.
//!
//! - **F6 / Shift-F6** cycle rail → sidebar → main → composer → right panel; a hidden sidebar
//!   (collapsed, or a compact window's) is still a stop, and shows when F6 lands in it, with
//!   focus on the open channel. The composer is a stop while a channel is open, landing in its
//!   field.
//! - **The composer** (S5, `kizuna_feature_composer`) sits under the main column, its own form
//!   landmark ("Composer") beside the main one, as a cached region of the height it measured as it last drew: typing in it
//!   redraws it and this arrangement, never the column, the header or the message list.
//! - **⌘⇧A** shows the threads inbox; a thread opened (from it, or a thread summary) shows in
//!   the right panel, which opens if it was closed.
//! - **⌘⇧D** shows or hides the sidebar (over the main pane in a compact window, where the open
//!   workspace's rail tile does the same), **⌘.** the right panel; **Esc** closes whichever is
//!   over the main pane. **⌘N** starts a new message and **⌘⇧K** shows every DM (S8: the DM
//!   feature's dialogs, kept here, answer them anywhere in the window).
//! - **Splitters** drag or nudge (← →, announced in points) the panes' widths; the sizes are
//!   the account's layout, sent when the pointer or key comes up ([`panes`]).
//! - **Focus** follows the panes ([`actions`]): into the sidebar's open row and the right
//!   panel as they open, back as they close.
//! - **OS notifications** ([`kizuna_feature_inbox::Alerts`], S10) post while this window
//!   isn't showing their conversation; answering one brings the window forward where it
//!   happened (a summary: the Inbox; a thread's: its channel, the thread in the right panel).
//!
//! While a screen reader has the accessibility tree on, the regions are drawn uncached
//! ([`kizuna_ui_kit::a11y::cached`]): GPUI keeps a reused cached view's nodes out of the tree.

mod actions;
mod banner;
mod header;
mod main_column;
mod main_pane;
pub mod names;
mod nav;
mod panes;
mod parts;
mod people;
mod rail;
mod right_panel;
mod sidebar;
mod sidebar_rows;
mod status_bar;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyUpEvent,
    MouseButton, MouseUpEvent, StyleRefinement, Subscription, WeakFocusHandle, px,
};
use kizuna_feature_composer::{ComposerView, WallClock};
use kizuna_feature_dms::{DmDialogs, DmsEvent};
use kizuna_feature_inbox::{Alerts, AlertsEvent, Focused};
use kizuna_feature_messaging::Clock;
use kizuna_feature_people::{Offers, PeopleHost};
use kizuna_session::{Observed, Session, Topic, observe_topic};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::focus::{self, Regions};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::SizeClass;
use kizuna_ui_kit::shell::{Edge, Pane, PaneFill, Placement, Side, arrange, splitter};

pub use self::nav::{Nav, Place};
use self::panes::Panes;
use crate::main_view::MainEvent;

use names::{COMPOSER, DETAILS, MAIN, RAIL, SIDEBAR};

/// The kit's tone for a view model's.
const fn tone(tone: kizuna_client_view::Tone) -> Tone {
    use kizuna_client_view::Tone as T;
    match tone {
        T::Neutral => Tone::Neutral,
        T::Accent => Tone::Accent,
        T::Success => Tone::Success,
        T::Warning => Tone::Warning,
        T::Danger => Tone::Danger,
        T::Info => Tone::Info,
    }
}

pub struct Shell {
    session: Entity<Session>,
    root: FocusHandle,
    regions: Regions,
    panes: Panes,
    nav: Entity<Nav>,
    rail: Entity<rail::Rail>,
    sidebar: Entity<Pane>,
    /// The sidebar's content: its open row is where F6 lands while it is hidden.
    sidebar_rows: Entity<sidebar::Sidebar>,
    right: Entity<Pane>,
    /// The right panel's content, and what it shows in place of its details (S11).
    details: Entity<right_panel::RightPanel>,
    right_content: Option<(people::RightContent, Subscription)>,
    /// The profile popover and the status editor, and what they ask of the shell (S11).
    people: Entity<PeopleHost>,
    /// The right panel's close button: focus goes there as the panel opens.
    details_entry: FocusHandle,
    /// Where focus was as the right panel opened, to go back to as it closes.
    before_details: Option<WeakFocusHandle>,
    header: Entity<header::Header>,
    column: Entity<main_column::MainColumn>,
    status_bar: Entity<status_bar::StatusBar>,
    /// The open channel's composer, under the main column.
    composer: Entity<ComposerView>,
    /// The DM dialogs (new message, add people, rename, leave).
    dms: Entity<DmDialogs>,
    /// The do not disturb schedule's dialog, opened from the presence picker (S10's, S11).
    schedule: Slot<Dialog>,
    sidebar_splitter: FocusHandle,
    right_splitter: FocusHandle,
    /// The OS notifications this window answers.
    _alerts: Entity<Alerts>,
    _layout: Observed,
    _subscriptions: [Subscription; 8],
}

impl EventEmitter<MainEvent> for Shell {}

impl Shell {
    /// The shell on `session`; `note` is said once in the main pane.
    pub fn new(
        session: Entity<Session>,
        note: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        kizuna_feature_dms::init(cx);
        let mut regions = Regions::new(&[RAIL, SIDEBAR, MAIN, COMPOSER, DETAILS], cx);
        let nav = cx.new(|cx| Nav::new(session.clone(), cx));
        let container = |name: &str| regions.container(name).clone();
        let people = {
            let (session, fallback) = (session.clone(), container(MAIN));
            cx.new(|cx| {
                let mut host = PeopleHost::new(session, &fallback);
                // A profile's Message (S8) and the do not disturb schedule (S10); Settings
                // (S17) isn't built yet.
                let offers = Offers {
                    message: true,
                    dnd_schedule: true,
                    settings: false,
                };
                host.set_offers(offers, cx);
                host
            })
        };
        let people_asked = cx.subscribe_in(&people, window, |shell, _, event, window, cx| {
            shell.people_asked(event, window, cx);
        });
        let place_moved = cx.observe_in(&nav, window, |shell, _, window, cx| {
            shell.follow_workspace(window, cx);
        });
        let rail = {
            let (session, nav, c) = (session.clone(), nav.clone(), container(RAIL));
            cx.new(|cx| rail::Rail::new(session, nav, c, cx))
        };
        let rail_asked = cx.subscribe_in(&rail, window, |shell, _, event, window, cx| {
            shell.rail_asked(event, window, cx);
        });
        let sidebar_rows = {
            let (session, nav, c) = (session.clone(), nav.clone(), container(SIDEBAR));
            let people = people.clone();
            cx.new(|cx| sidebar::Sidebar::new(session, nav, c, people, cx))
        };
        let details_entry = cx.focus_handle().tab_stop(true);
        focus::name_with(
            &details_entry,
            || format!("button:{}", right_panel::CLOSE),
            cx,
        );
        let details = {
            let (c, close) = (container(DETAILS), details_entry.clone());
            cx.new(|_| right_panel::RightPanel::new(c, close))
        };
        let shown = details.clone();
        // A pane that closes with focus in it gives it to the main pane.
        let fallback = container(MAIN);
        let this = cx.weak_entity();
        let sidebar = cx.new(|cx| {
            let this = this.clone();
            Pane::new(
                SIDEBAR,
                Side::Left,
                PaneFill::Sidebar,
                sidebar_rows.clone(),
                &fallback,
                cx,
            )
            .on_dismiss(move |_, cx| {
                this.update(cx, |shell, cx| shell.set_peek(false, cx)).ok();
            })
        });
        let right = cx.new(|cx| {
            Pane::new(DETAILS, Side::Right, PaneFill::App, shown, &fallback, cx).on_dismiss(
                move |window, cx| {
                    this.update(cx, |shell, cx| shell.set_right_open(false, window, cx))
                        .ok();
                },
            )
        });
        let header = {
            let (session, nav) = (session.clone(), nav.clone());
            cx.new(|cx| header::Header::new(session, nav, cx))
        };
        let main = {
            let (session, nav, people) = (session.clone(), nav.clone(), people.clone());
            cx.new(|cx| main_pane::MainPane::new(session, nav, people, note, window, cx))
        };
        let forward = cx.subscribe(&main, |_, _, event: &MainEvent, cx| cx.emit(*event));
        let threads = cx.subscribe_in(
            &main,
            window,
            |shell, _, event: &main_pane::PaneEvent, window, cx| {
                let main_pane::PaneEvent::OpenThread(thread) = *event;
                shell.open_thread(thread, window, cx);
            },
        );
        let banner = cx.new(|cx| banner::Banner::new(session.clone(), cx));
        let column = {
            let (c, header) = (container(MAIN), header.clone());
            cx.new(|_| main_column::MainColumn::new(c, banner, header, main))
        };
        let status_bar = cx.new(|cx| status_bar::StatusBar::new(&session, cx));
        let composer = {
            let (session, c) = (session.clone(), container(COMPOSER));
            // The message list's clock, so a send's time and the list's agree.
            let wall: WallClock = Rc::new(|cx: &App| Clock::current(cx).now_ms());
            cx.new(|cx| ComposerView::new(session, c, wall, cx))
        };
        // The composer writes to the open channel.
        let follow = cx.observe(&nav, |shell: &mut Self, _, cx| shell.follow_channel(cx));
        let dms = {
            let (session, fallback) = (session.clone(), container(MAIN));
            cx.new(|cx| DmDialogs::new(session, &fallback, cx))
        };
        let schedule = Slot::new(&container(MAIN));
        let dm_asked = cx.subscribe(&dms, |shell: &mut Self, _, event: &DmsEvent, cx| {
            let place = match *event {
                DmsEvent::Open(channel) => Place::Dm(channel),
                DmsEvent::All => Place::DirectMessages,
            };
            shell.nav.update(cx, |nav, cx| nav.open(place, cx));
        });
        let layout = observe_topic(&session, Topic::Layout, cx, |shell: &mut Self, _, cx| {
            if shell.panes.heard(&shell.session, cx) {
                shell.follow_right(cx);
                cx.notify();
            }
        });
        let panes = Panes::new(&session, cx);
        let alerts = {
            let (handle, nav) = (window.window_handle(), nav.downgrade());
            let me = cx.weak_entity();
            let focused: Focused = std::rc::Rc::new(move |cx: &App| {
                let Some(nav) = nav.upgrade().filter(|_| cx.active_window() == Some(handle)) else {
                    return Vec::new();
                };
                let mut open = match nav.read(cx).place() {
                    Some(Place::Channel(channel) | Place::Dm(channel)) => vec![channel],
                    _ => Vec::new(),
                };
                // A thread open beside it is in view too (S9).
                open.extend(
                    me.upgrade()
                        .and_then(|shell| shell.read(cx).open_thread_channel(cx)),
                );
                open
            });
            let session = session.clone();
            cx.new(|cx| Alerts::new(session, focused, cx))
        };
        let alerted = cx.subscribe_in(&alerts, window, |shell, _, event, window, cx| {
            let AlertsEvent::Open(target) = *event;
            window.activate_window();
            shell.nav.update(cx, |nav, cx| match target {
                Some(target) => nav.open_target(target, cx),
                None => nav.open(Place::Inbox, cx),
            });
            // In a thread: the thread too, in the right panel (S9).
            let thread = target.and_then(|t| main_pane::thread_of(t, &shell.session, cx));
            if let Some(thread) = thread {
                shell.open_thread(thread, window, cx);
            }
        });
        let entry = composer.read(cx).focus_handle(cx);
        regions.set_entry(COMPOSER, &entry);
        regions.set_entry(DETAILS, &details_entry);
        let shell = Self {
            session,
            root: cx.focus_handle(),
            regions,
            panes,
            nav,
            rail,
            sidebar,
            sidebar_rows,
            right,
            details,
            right_content: None,
            people,
            details_entry,
            before_details: None,
            header,
            column,
            status_bar,
            composer,
            dms,
            schedule,
            sidebar_splitter: cx.focus_handle().tab_stop(true),
            right_splitter: cx.focus_handle().tab_stop(true),
            _alerts: alerts,
            _layout: layout,
            _subscriptions: [
                forward,
                rail_asked,
                follow,
                dm_asked,
                alerted,
                people_asked,
                place_moved,
                threads,
            ],
        };
        shell.follow_right(cx);
        shell.follow_channel(cx);
        shell
    }

    /// The composer writes to the channel open now (none: it hides).
    fn follow_channel(&self, cx: &mut Context<Self>) {
        // A channel of the open workspace, or a DM (S8: no workspace's).
        let open = {
            let nav = self.nav.read(cx);
            match nav.place() {
                Some(Place::Dm(channel)) => Some((None, channel)),
                _ => nav
                    .workspace()
                    .zip(nav.channel())
                    .map(|(w, c)| (Some(w), c)),
            }
        };
        self.composer
            .update(cx, |composer, cx| composer.open(open, cx));
        cx.notify();
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let l = &theme.layout;
        let width = window.viewport_size().width;
        let class = SizeClass::from_width(width, l);
        let a = arrange(self.panes.sizes, width, class, self.panes.peek, &theme);
        self.sidebar.update(cx, |p, _| p.set_placement(a.sidebar));
        self.right.update(cx, |p, _| p.set_placement(a.right));
        self.regions.set_revealable(SIDEBAR, !a.sidebar.is_shown());
        if let Some(entry) = self.sidebar_rows.update(cx, |s, cx| s.entry(cx)) {
            self.regions.set_entry(SIDEBAR, &entry);
        }
        let this = cx.weak_entity();

        let root = div()
            .id("shell")
            .track_focus(&self.root)
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::toggle_right))
            .on_action(cx.listener(Self::toggle_members))
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::show_threads))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseUpEvent, _, cx| shell.save(cx)),
            )
            .on_key_up(cx.listener(|shell, _: &KeyUpEvent, _, cx| shell.save(cx)));
        let root = kizuna_feature_dms::on_actions(root, &self.dms);
        let root = focus::region_keys(root, actions::regions, actions::reveal, cx);

        let mut row = div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(a11y::cached(
                self.rail.clone(),
                StyleRefinement::default().flex_none().h_full().w(l.rail),
                window,
            ))
            .child(self.sidebar.clone());
        if a.sidebar_splitter {
            let docked = match a.sidebar {
                Placement::Docked(w) => Some(w),
                _ => None,
            };
            let this = this.clone();
            row = row.child(
                splitter(
                    "sidebar-splitter",
                    names::SIDEBAR_WIDTH,
                    &self.sidebar_splitter,
                    Edge::Right,
                    docked,
                    l,
                    move |w, _, cx| {
                        this.update(cx, |shell, cx| shell.resize_sidebar(w, cx))
                            .ok();
                    },
                )
                .collapsible(self.panes.sizes.sidebar_width(l)),
            );
        }
        // The slot is the shell's (uncached), so the main pane's bounds are measured here. The
        // composer goes under the column, at the height it measured (drawn uncached until it
        // has).
        let composer = self.composer.read(cx);
        let composer = composer.channel().is_some().then(|| {
            let height = composer.height();
            if height > px(0.) {
                a11y::cached(
                    self.composer.clone(),
                    StyleRefinement::default().flex_none().w_full().h(height),
                    window,
                )
            } else {
                div()
                    .flex_none()
                    .w_full()
                    .child(self.composer.clone())
                    .into_any_element()
            }
        });
        row = row.child(
            div()
                .id(MAIN)
                .debug_selector(|| MAIN.into())
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(a11y::cached(
                    self.column.clone(),
                    StyleRefinement::default().flex_1().min_h_0().w_full(),
                    window,
                ))
                .children(composer),
        );
        if let Placement::Docked(w) = a.right {
            row = row.child(
                splitter(
                    "right-splitter",
                    names::DETAILS_WIDTH,
                    &self.right_splitter,
                    Edge::Left,
                    Some(w),
                    l,
                    move |w, _, cx| {
                        this.update(cx, |shell, cx| shell.resize_right(w, cx)).ok();
                    },
                )
                .panel(l),
            );
        }
        row = row.child(self.right.clone());
        root.size_full()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_app)
            .child(row)
            .child(a11y::cached(
                self.status_bar.clone(),
                StyleRefinement::default()
                    .flex_none()
                    .w_full()
                    .h(l.statusbar),
                window,
            ))
            .child(self.dms.clone())
            // The profile popover and the status editor, over everything.
            .child(self.people.clone())
            .children(self.schedule.render())
    }
}
