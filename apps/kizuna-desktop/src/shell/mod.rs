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
//! - **⌘⇧A** shows the threads inbox; a thread opened (from it, a thread summary, or a forum's
//!   post) shows in the right panel, which opens if it was closed; so does a forum's new post.
//! - **⌘⇧D** shows or hides the sidebar (over the main pane in a compact window, where the open
//!   workspace's rail tile does the same), **⌘.** the right panel; **Esc** closes whichever is
//!   over the main pane. **⌘N** starts a new message and **⌘⇧K** shows every DM (S8: the DM
//!   feature's dialogs, kept here, answer them anywhere in the window).
//! - **Splitters** drag or nudge (← →, announced in points) the panes' widths; the sizes are
//!   the account's layout, sent when the pointer or key comes up ([`panes`]).
//! - **Focus** follows the panes ([`actions`]): into the sidebar's open row and the right
//!   panel as they open, back as they close. Focus taken away with what had it (another
//!   workspace opened, a panel's content replaced) lands in its pane, else the main pane.
//! - **⌘K** opens the quick switcher, **⌘F** the search overlay ([`search`], S15).
//! - **Notifications** ([`notices`], S10) show in this window while it is in use, else through
//!   the OS, unless it shows their conversation; answering one opens where it happened, at the
//!   message ([`opening`]). **⌘⇧I** shows the Inbox.
//!
//! While a screen reader has the accessibility tree on, the regions are drawn uncached
//! ([`kizuna_ui_kit::a11y::cached`]): GPUI keeps a reused cached view's nodes out of the tree.

mod actions;
mod admin;
mod banner;
mod channels;
mod composer_pane;
mod forum;
mod gated;
mod header;
mod inbox_place;
mod joining;
mod link;
mod main_column;
mod main_pane;
mod message_asks;
pub mod names;
mod nav;
mod notices;
mod opening;
mod panes;
mod parts;
mod people;
mod rail;
mod reopen;
mod right_panel;
mod row;
mod rules;
mod search;
mod settings;
mod sidebar;
mod sidebar_rows;
mod status_bar;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyUpEvent,
    MouseButton, MouseUpEvent, StyleRefinement, Subscription, WeakFocusHandle,
};
use kizuna_feature_channels::{ChannelDialogs, DetailsPanel};
use kizuna_feature_composer::{ComposerView, WallClock};
use kizuna_feature_dms::{DmDialogs, DmsEvent};
use kizuna_feature_forum::ForumDialogs;
use kizuna_feature_messaging::Clock;
use kizuna_feature_people::{Offers, PeopleHost};
use kizuna_feature_search::SearchHost;
use kizuna_session::{Observed, Session};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::focus::{self, Regions};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::SizeClass;
use kizuna_ui_kit::shell::{Pane, PaneFill, Side, arrange};

pub use self::gated::{Gated, composer_of};
pub use self::nav::{Nav, Place};
use self::panes::Panes;
use crate::main_view::MainEvent;

use names::{COMPOSER, DETAILS, MAIN, RAIL, SIDEBAR};
use parts::tone;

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
    /// What the right panel still draws as it closes, until it has (`people.rs`).
    right_leaving: Option<(people::RightContent, Subscription)>,
    /// What the right panel showed as it last closed fully: ⌘. shows it again.
    right_last: Option<(reopen::LastContent, Option<kizuna_session::WorkspaceId>)>,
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
    /// The newcomer's rules step, in the composer's place while it shows (G26).
    rules: rules::Rules,
    /// The DM dialogs (new message, add people, rename, leave).
    dms: Entity<DmDialogs>,
    /// The channel dialogs, and the open channel's details (S14).
    channels: Entity<ChannelDialogs>,
    channel_details: Entity<DetailsPanel>,
    /// The forum dialogs: a post edited, a forum's tags.
    forums: Entity<ForumDialogs>,
    /// The new posts' composer, once one was started ([`forum`]).
    post_composer: Option<Entity<ComposerView>>,
    _channels: Vec<Subscription>,
    /// The quick switcher and the search overlay (S15).
    search: Entity<SearchHost>,
    /// The do not disturb schedule's dialog, opened from the presence picker (S10's, S11).
    schedule: Slot<Dialog>,
    /// Settings, in place of the sidebar and the main pane while open (S17).
    settings: settings::Open,
    sidebar_splitter: FocusHandle,
    right_splitter: FocusHandle,
    /// A workspace's settings, open in place of the sidebar and the main pane (S18).
    admin: Option<admin::Open>,
    /// The toasts, the alerts, and what answering one opens.
    notices: notices::Notices,
    _layout: Observed,
    _subscriptions: [Subscription; 9],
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
                // A profile's Message (S8), the do not disturb schedule (S10), Settings (S17).
                let offers = Offers {
                    message: true,
                    dnd_schedule: true,
                    settings: true,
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
            shell.follow_channels(window, cx);
            shell.follow_admin(window, cx);
        });
        let (channels, channel_details, channels_asked) =
            channels::parts(&session, &container(MAIN), window, cx);
        let forums = {
            let (session, fallback) = (session.clone(), container(MAIN));
            cx.new(|cx| ForumDialogs::new(session, &fallback, cx))
        };
        let rail = {
            let (session, nav, c) = (session.clone(), nav.clone(), container(RAIL));
            let people = people.clone();
            cx.new(|cx| rail::Rail::new(session, nav, c, people, cx))
        };
        let rail_asked = cx.subscribe_in(&rail, window, |shell, _, event, window, cx| {
            shell.rail_asked(event, window, cx);
        });
        let sidebar_rows = {
            let (session, nav, c) = (session.clone(), nav.clone(), container(SIDEBAR));
            let (people, dialogs) = (people.clone(), channels.clone());
            cx.new(|cx| sidebar::Sidebar::new(session, nav, c, people, dialogs, window, cx))
        };
        let details_entry = cx.focus_handle().tab_stop(true);
        focus::name_with(
            &details_entry,
            || format!("button:{}", right_panel::CLOSE),
            cx,
        );
        let details = {
            let (c, close, body) = (
                container(DETAILS),
                details_entry.clone(),
                channel_details.clone(),
            );
            cx.new(|_| right_panel::RightPanel::new(c, close, body))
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
            let closed = this.clone();
            Pane::new(DETAILS, Side::Right, PaneFill::App, shown, &fallback, cx)
                .on_dismiss(move |window, cx| {
                    this.update(cx, |shell, cx| shell.set_right_open(false, window, cx))
                        .ok();
                })
                .on_closed(move |_, cx| {
                    closed.update(cx, |shell, cx| shell.right_closed(cx)).ok();
                })
        });
        let header = {
            let (session, nav) = (session.clone(), nav.clone());
            cx.new(|cx| header::Header::new(session, nav, cx))
        };
        let main = {
            let (session, nav, people) = (session.clone(), nav.clone(), people.clone());
            let dialogs = (channels.clone(), forums.clone());
            cx.new(|cx| main_pane::MainPane::new(session, nav, people, dialogs, note, window, cx))
        };
        let forward = cx.subscribe(&main, |_, _, event: &MainEvent, cx| cx.emit(*event));
        let threads = cx.subscribe_in(
            &main,
            window,
            |shell, _, event: &main_pane::PaneEvent, window, cx| {
                shell.pane_asked(*event, window, cx);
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
        let (search, searched) = search::host(session.clone(), &nav, &container(MAIN), window, cx);
        let schedule = Slot::new(&container(MAIN));
        let dm_asked = cx.subscribe(&dms, |shell: &mut Self, _, event: &DmsEvent, cx| {
            let place = match *event {
                DmsEvent::Open(channel) => Place::Dm(channel),
                DmsEvent::All => Place::DirectMessages,
            };
            shell.nav.update(cx, |nav, cx| nav.open(place, cx));
        });
        let layout = actions::observe_layout(&session, window, cx);
        let panes = Panes::new(&session, cx);
        let notices = notices::Notices::new(&session, &nav, &container(MAIN), window, cx);
        let lost = actions::on_focus_lost(window, cx);
        let entry = composer.read(cx).focus_handle(cx);
        regions.set_entry(COMPOSER, &entry);
        let rules = rules::Rules::new(session.clone(), cx);
        regions.set_entry(DETAILS, &details_entry);
        let mut shell = Self {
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
            right_leaving: None,
            right_last: None,
            people,
            details_entry,
            before_details: None,
            header,
            column,
            status_bar,
            composer,
            rules,
            dms,
            channels,
            channel_details,
            forums,
            post_composer: None,
            _channels: channels_asked,
            search,
            schedule,
            settings: settings::Open::default(),
            sidebar_splitter: cx.focus_handle().tab_stop(true),
            right_splitter: cx.focus_handle().tab_stop(true),
            admin: None,
            notices,
            _layout: layout,
            _subscriptions: [
                forward,
                rail_asked,
                follow,
                dm_asked,
                people_asked,
                place_moved,
                threads,
                searched,
                lost,
            ],
        };
        shell.follow_right(cx);
        shell.follow_channel(cx);
        shell.follow_channels(window, cx);
        shell
    }

    /// The composer writes to the channel open now (none, or a forum: it hides).
    fn follow_channel(&self, cx: &mut Context<Self>) {
        // A channel of the open workspace, or a DM (S8: no workspace's); a forum takes posts
        // only (S16: New post starts one in the right panel).
        let open = {
            let nav = self.nav.read(cx);
            match nav.place() {
                Some(Place::Dm(channel)) => Some((None, channel)),
                _ if nav.forum().is_some() => None,
                _ => nav
                    .workspace()
                    .zip(nav.channel())
                    .map(|(w, c)| (Some(w), c)),
            }
        };
        self.composer
            .update(cx, |composer, cx| composer.open(open, cx));
        self.follow_rules(cx);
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
        let settings = self.settings.view().cloned();
        let covered = self.covered();
        self.regions
            .set_revealable(SIDEBAR, !covered && !a.sidebar.is_shown());
        // The sidebar hidden, your avatar moves to the rail's foot (§9.5).
        let account_on_rail = !a.sidebar.is_shown();
        let rail_changed = self
            .rail
            .update(cx, |rail, _| rail.set_account_shown(account_on_rail));
        if let Some(entry) = self.sidebar_rows.update(cx, |s, cx| s.entry(cx)) {
            // A row of the sidebar's virtual list: it may be scrolled away.
            self.regions.set_far_entry(SIDEBAR, &entry);
        }

        let root = div()
            .id("shell")
            .track_focus(&self.root)
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::toggle_right))
            .on_action(cx.listener(Self::toggle_members))
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::show_threads))
            .on_action(cx.listener(Self::show_inbox))
            .on_action(cx.listener(Self::toggle_pins))
            .on_action(cx.listener(Self::show_details))
            .on_action(cx.listener(Self::open_settings_action))
            .on_action(cx.listener(Self::open_admin))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseUpEvent, _, cx| shell.save(cx)),
            )
            .on_key_up(cx.listener(|shell, _: &KeyUpEvent, _, cx| shell.save(cx)));
        let root = self.note_use(root);
        let root = kizuna_feature_dms::on_actions(root, &self.dms);
        let root = kizuna_feature_search::on_actions(root, &self.search);
        let root = focus::region_keys(root, actions::regions, actions::reveal, cx);

        let row = div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(if rail_changed {
                div()
                    .flex_none()
                    .h_full()
                    .w(l.rail)
                    .child(self.rail.clone())
                    .into_any_element()
            } else {
                a11y::cached(
                    self.rail.clone(),
                    StyleRefinement::default().flex_none().h_full().w(l.rail),
                    window,
                )
            });
        // Settings in place of the sidebar, the main pane and the right panel (S17), over a
        // workspace's settings (S18) if those are open too.
        let row = match (settings, self.admin_screen()) {
            (Some(settings), _) => row.child(a11y::cached(
                settings,
                StyleRefinement::default().flex_1().min_w_0().h_full(),
                window,
            )),
            (None, Some(screen)) => row.child(kizuna_feature_admin::AdminScreen::element(
                &screen, window, cx,
            )),
            (None, None) => self.panes(row, &a, window, cx),
        };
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
            .child(self.channels.clone())
            .child(self.forums.clone())
            .child(self.search.clone())
            // The profile popover and the status editor, over everything.
            .child(self.people.clone())
            .children(self.schedule.render())
            .child(self.toasts(cx))
    }
}
