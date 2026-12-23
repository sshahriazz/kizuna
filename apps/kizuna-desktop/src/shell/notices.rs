//! What the shell says in passing: its toasts (docs/04 §9.9 *Toast*), and the alerts, which show
//! as one while the window is in front and in use, else through the OS
//! ([`kizuna_feature_inbox::Alerts`], S10, G155). Answering one brings the window forward where
//! it happened ([`super::opening`]; a summary: the Inbox).
//!
//! The toasts stand over the status bar and over the composers (the channel's, or the right
//! panel's if it is taller), so none covers what is being typed. ⌘⇧I shows the Inbox, with
//! focus in its list.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, MouseDownEvent, MouseMoveEvent, ScrollEvent,
    Subscription, Window,
};
use kizuna_feature_inbox::{Alerts, AlertsEvent, InView, ShowInbox, Watching};
use kizuna_session::Session;
use kizuna_ui_kit::overlay::{ToastTone, Toaster, dismiss_all, toast};
use kizuna_ui_kit::prelude::*;

use super::Shell;
use super::gated::composer_of;
use super::nav::{Nav, Place};
use super::opening::{Asked, Pending, Root};

/// How long after the last key, click, scroll or move of the pointer in the window someone is
/// taken to be at it.
const IN_USE_FOR: Duration = Duration::from_secs(60);

/// When the window was last used.
type Used = Rc<Cell<Option<Instant>>>;

/// The shell's toasts and alerts, and what answering one is still opening.
pub(super) struct Notices {
    pub(super) toaster: Entity<Toaster>,
    alerts: Entity<Alerts>,
    used: Used,
    /// A notification being opened.
    pub(super) opening: Option<Pending>,
    /// A search result's thread whose root is being looked up.
    pub(super) root: Option<Root>,
    _answered: Subscription,
    _keys: Subscription,
    _zone: Subscription,
}

impl Notices {
    /// The notices of the window on `session`; a toast leaving with focus in it gives it to
    /// `fallback`.
    pub(super) fn new(
        session: &Entity<Session>,
        nav: &Entity<Nav>,
        fallback: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) -> Self {
        let toaster = cx.new(|cx| Toaster::new(fallback, cx));
        let used = Used::default();
        let watching = watching(nav, &used, window, cx);
        let alerts = {
            let (session, toaster) = (session.clone(), toaster.clone());
            cx.new(|cx| Alerts::new(session, watching, toaster, cx))
        };
        let answered = cx.subscribe_in(&alerts, window, |shell, _, event, window, cx| {
            let AlertsEvent::Open { to, reply } = *event;
            window.activate_window();
            // A dialog or a menu open here isn't left over what it goes to.
            dismiss_all(window, cx);
            match to {
                Some(to) => shell.open_notice(to, Asked::Alert { reply }, window, cx),
                None => shell.show_inbox(&ShowInbox, window, cx),
            }
        });
        // Every key in the window, wherever focus is (nowhere, too) and whatever takes it.
        let keys = {
            let (handle, used) = (window.window_handle(), used.clone());
            cx.intercept_keystrokes(move |_, window, cx| {
                if window.window_handle() == handle {
                    used.set(Some(cx.background_executor().now()));
                }
            })
        };
        // The device may have changed its time zone while the window was away.
        let zone = cx.observe_window_activation(window, |_, window, cx| {
            if window.is_window_active() {
                crate::clocks::follow_zone(cx);
            }
        });
        Self {
            toaster,
            alerts,
            used,
            opening: None,
            root: None,
            _answered: answered,
            _keys: keys,
            _zone: zone,
        }
    }
}

/// What the window shows now, and whether someone is at it.
fn watching(nav: &Entity<Nav>, used: &Used, window: &Window, cx: &Context<Shell>) -> Watching {
    let (handle, nav, used) = (window.window_handle(), nav.downgrade(), used.clone());
    let me = cx.weak_entity();
    Rc::new(move |cx: &App| {
        let Some(nav) = nav.upgrade().filter(|_| cx.active_window() == Some(handle)) else {
            return InView::default();
        };
        let shell = me.upgrade();
        let covered = shell.as_ref().is_some_and(|s| s.read(cx).covered());
        let mut open = match nav.read(cx).place() {
            _ if covered => Vec::new(),
            Some(Place::Channel(channel) | Place::Dm(channel)) => vec![channel],
            _ => Vec::new(),
        };
        // A thread open beside it is in view too (S9).
        open.extend(
            shell
                .filter(|_| !covered)
                .and_then(|shell| shell.read(cx).open_thread_channel(cx)),
        );
        let now = cx.background_executor().now();
        let in_use = used
            .get()
            .is_some_and(|at| now.saturating_duration_since(at) < IN_USE_FOR);
        InView { open, in_use }
    })
}

impl Shell {
    /// Notes each click, scroll and move of the pointer in the window (it redraws nothing);
    /// keys are heard before they go anywhere.
    pub(super) fn note_use(&self, root: Stateful<Div>) -> Stateful<Div> {
        let note = || {
            let used = self.notices.used.clone();
            move |cx: &mut App| used.set(Some(cx.background_executor().now()))
        };
        let (press, scroll, moved) = (note(), note(), note());
        root.capture_any_mouse_down(move |_: &MouseDownEvent, _, cx| press(cx))
            .on_scroll(move |_: &ScrollEvent, _, cx| scroll(cx))
            .on_mouse_move(move |_: &MouseMoveEvent, _, cx| moved(cx))
    }

    /// The toasts, drawn last, clear of the status bar and the composers.
    pub(super) fn toasts(&self, cx: &mut Context<Self>) -> AnyElement {
        let bar = cx.theme().layout.statusbar;
        let clear = bar + self.composers(cx);
        self.notices
            .toaster
            .update(cx, |toaster, cx| toaster.keep_clear(clear, cx));
        Toaster::layer(&self.notices.toaster)
    }

    /// The height of the tallest composer at the window's foot.
    fn composers(&self, cx: &App) -> Pixels {
        if self.covered() {
            return Pixels::ZERO;
        }
        let main = match self.nav.read(cx).place() {
            Some(Place::Channel(_) | Place::Dm(_)) => self.composer.read(cx).height(),
            _ => Pixels::ZERO,
        };
        let thread = self
            .thread_panel()
            .filter(|_| self.panes.sizes.right_open)
            .and_then(|panel| composer_of(panel.read(cx).composer(), cx))
            .map_or(Pixels::ZERO, |composer| composer.read(cx).height());
        main.max(thread)
    }

    /// Settings or a workspace's settings stand in place of the panes.
    pub(super) fn covered(&self) -> bool {
        self.settings.view().is_some() || self.admin.is_some()
    }

    /// Whatever is over the main pane goes: Settings, a workspace's settings, the sidebar or
    /// the right panel over a compact window's.
    pub(super) fn uncover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.peek {
            self.set_peek(false, cx);
        }
        if self.right.read(cx).placement().is_over() {
            self.set_right_open(false, window, cx);
        }
        if self.settings.view().is_some() {
            self.close_settings(window, cx);
        }
        if self.admin.is_some() {
            self.close_admin(window, cx);
        }
    }

    /// Says `sentence` in a toast.
    pub(super) fn say(
        &self,
        sentence: impl Into<SharedString>,
        tone: ToastTone,
        cx: &mut Context<Self>,
    ) {
        self.notices.toaster.update(cx, |t, cx| {
            t.push(toast(sentence).tone(tone), cx);
        });
    }

    /// "Preview a notification".
    pub(super) fn preview_notice(&self, cx: &mut Context<Self>) {
        self.notices
            .alerts
            .update(cx, |alerts, cx| alerts.preview(cx));
    }

    /// ⌘⇧I: the Inbox, with focus in its list (or its filters, with nothing listed).
    pub(super) fn show_inbox(
        &mut self,
        _: &ShowInbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.uncover(window, cx);
        self.nav.update(cx, |nav, cx| nav.open(Place::Inbox, cx));
        let main = self.column.read(cx).main().clone();
        // The screen is made as the place changes: keys go there after that.
        cx.defer_in(window, move |_, window, cx| {
            let inbox = main.read(cx).inbox.as_ref().map(|(inbox, _)| inbox.clone());
            if let Some(inbox) = inbox {
                inbox.update(cx, |inbox, cx| inbox.land(window, cx));
            }
        });
    }

    /// The window's toasts (tests).
    #[must_use]
    pub const fn toaster(&self) -> &Entity<Toaster> {
        &self.notices.toaster
    }
}
