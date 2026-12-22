//! What the shell does when asked (docs/04 §5, §5.1, §11.2): show or hide the sidebar (⌘⇧D, or
//! the open workspace's rail tile in a compact window) and the right panel (⌘., the Details
//! button, its close button), close what is over the main pane (Esc), resize and save the
//! panes, and where focus goes as they open and close.
//!
//! - The sidebar, shown in a compact window, takes focus on its open row ([`Shell::render`] sets
//!   it as the region's entry each time it draws).
//! - The right panel takes focus as it opens (on its close button) and, closing with focus in
//!   it, gives focus back to where it was before, or to the main pane. What it shows stays
//!   drawn until it has closed (`people.rs`).
//! - The account's layout changed on another device: the panes follow, and the right panel
//!   opens or closes just as it does here, except that opening doesn't take focus from the
//!   composer you may be typing in. A change of ours still unsent (a drag) keeps what we
//!   changed and takes the rest ([`super::panes`]).
//! - ⌘⇧A shows the threads inbox; a thread opened shows in the right panel (in place of what it
//!   showed), which opens with focus on Close thread (S9).

use std::rc::Rc;

use gpui::{
    AnyView, AppContext as _, Context, Entity, FocusHandle, Subscription, WeakFocusHandle, Window,
};
use kizuna_client_view::composer::words as composer_words;
use kizuna_client_view::threads::PostHead;
use kizuna_feature_composer::names::REPLY_COMPOSER;
use kizuna_feature_composer::{ComposerView, WallClock};
use kizuna_feature_inbox::{Alerts, AlertsEvent, Focused};
use kizuna_feature_messaging::{ChannelScreen, Clock};
use kizuna_feature_threads::{PanelEvent, ShowThreads, ThreadPanel, ThreadRef, ThreadViews};
use kizuna_session::{ChannelId, Observed, Session, Topic, observe_topic};
use kizuna_ui_kit::Dismiss;
use kizuna_ui_kit::focus::Regions;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::SizeClass;
use kizuna_ui_kit::shell::{ToggleRightPanel, ToggleSidebar};

use super::gated::Gated;
use super::names::{DETAILS, MAIN, RAIL, SIDEBAR};
use super::nav::{Nav, Place};
use super::people::RightContent;
use super::rail::RailEvent;
use super::{Shell, right_panel};

impl Shell {
    pub(super) fn class(window: &Window, cx: &App) -> SizeClass {
        SizeClass::from_width(window.viewport_size().width, &cx.theme().layout)
    }

    /// The header's Details button follows the right panel.
    pub(super) fn follow_right(&self, cx: &mut Context<Self>) {
        let open = self.panes.sizes.right_open;
        self.header.update(cx, |h, cx| h.set_details_open(open, cx));
        self.details_shown(cx);
    }

    /// Shows or hides the sidebar over a compact window's main pane; the rail's open tile
    /// (its expanded state) follows.
    pub(super) fn set_peek(&mut self, peek: bool, cx: &mut Context<Self>) {
        self.panes.peek = peek;
        self.rail.update(cx, |rail, cx| rail.set_peek(peek, cx));
        cx.notify();
    }

    /// Opens or closes the right panel, saved in the account's layout. Opening moves focus into
    /// it, onto its close button (docs/04 §5): not drawn yet, it draws with focus already in
    /// it. Closing with focus in it gives focus back.
    pub(super) fn set_right_open(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.right_opens(open, false, window, cx);
    }

    /// [`Self::set_right_open`], or (`remote`) the account's layout heard from elsewhere:
    /// that opens it without moving focus (wherever focus is, a dialog, Settings, the
    /// switcher, the sidebar or the composer, it stays) and saves nothing back (a drag here
    /// may be half way).
    fn right_opens(
        &mut self,
        open: bool,
        remote: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was = self.panes.sizes.right_open;
        self.panes.sizes.right_open = open;
        if !remote {
            self.panes.save(&self.session, cx);
        }
        if open && !was {
            // Opened again while closing, it shows what it showed (if it still belongs here).
            self.right_reopened(window, cx);
            self.before_details = window.focused(cx).map(|h| h.downgrade());
            if !remote {
                window.focus(&self.details_entry, cx);
            }
        } else if was && !open {
            self.leave_details(window, cx);
            // What it shows stays drawn while it closes, then goes; ⌘. opens the details
            // again.
            self.right_closing(cx);
        }
        self.follow_right(cx);
        cx.notify();
    }

    /// The account's layout changed (another device, or the server): the panes follow. The
    /// right panel opens or closes as it does here, but opening it never moves focus.
    pub(super) fn layout_heard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.panes.sizes.right_open;
        if !self.panes.heard(&self.session, cx) {
            return;
        }
        let open = self.panes.sizes.right_open;
        if open != was {
            self.panes.sizes.right_open = was;
            self.right_opens(open, true, window, cx);
            if open {
                // As ⌘. here would: what it showed last, focus staying where it is.
                self.reopen_last(window, cx);
            }
        }
        self.follow_right(cx);
        cx.notify();
    }

    /// The right panel closed. If focus was in it, it goes back to where it was before the
    /// panel opened, if that is still on screen in another region, or else to the main pane.
    fn leave_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self
            .before_details
            .take()
            .and_then(|h: WeakFocusHandle| h.upgrade());
        let panel = self.regions.container(DETAILS).clone();
        let inside = panel.contains_focused(window, cx) || self.details_entry.is_focused(window);
        if !inside {
            return;
        }
        let in_a_region = |h: &FocusHandle| {
            [RAIL, SIDEBAR, MAIN]
                .iter()
                .any(|name| self.regions.container(name).contains(h, window))
        };
        match before.filter(|h| h.is_rendered(window) && in_a_region(h)) {
            Some(handle) => window.focus(&handle, cx),
            None => {
                self.regions.focus(MAIN, window, cx);
            }
        }
    }

    /// Shows `thread` in the right panel in place of what it showed (S11's member list or a
    /// profile), and opens it with focus on Close thread; Close thread (or ⌘.) closes it.
    pub(super) fn open_thread(
        &mut self,
        thread: ThreadRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.thread_content(thread, window, cx);
        self.open_right(window, cx);
    }

    /// `thread` in the right panel (whether it is open or not), unless it shows it already.
    pub(super) fn thread_content(
        &mut self,
        thread: ThreadRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = match &self.right_content {
            Some((RightContent::Thread(panel), _)) => {
                panel.read(cx).thread().thread == thread.thread
            }
            _ => false,
        };
        if !shown {
            let (session, close) = (self.session.clone(), self.details_entry.clone());
            let (people, handle) = (self.people.clone(), window.window_handle());
            // The replies are the message list's screen on the thread's channel, and the
            // composer S5's on it (features don't depend on each other: the app puts them
            // together).
            let replying = session.clone();
            let nav = self.nav.clone();
            let views = move |cx: &mut Context<ThreadPanel>| -> ThreadViews {
                let replies = {
                    let session = replying.clone();
                    cx.new(|cx| ChannelScreen::replies(session, thread, cx))
                };
                // The message list's clock, so a send's time and the list's agree.
                let wall: WallClock = Rc::new(|cx: &App| Clock::current(cx).now_ms());
                let composer = cx.new(|cx| {
                    let session = replying.clone();
                    let mut composer = ComposerView::new(session, cx.focus_handle(), wall, cx);
                    // Beside the main pane's: "Reply in thread", its field "Reply…".
                    composer.set_landmark(composer_words::REPLY_IN_THREAD, REPLY_COMPOSER);
                    composer.open(Some((thread.workspace, thread.thread)), cx);
                    composer
                });
                let (also, gone) = (composer.downgrade(), composer.downgrade());
                // The newcomer's rules step in its place until they agree (G26).
                let place = (thread.workspace, thread.channel);
                let gated = cx.new(|cx| Gated::new(composer.clone(), replying, nav, place, cx));
                // Its rows' Reply, Edit and Esc ask this composer, or the step (batch 1a).
                let rules = gated.read(cx).rules().clone();
                super::message_asks::wire_replies(
                    &replies,
                    (&composer, &rules),
                    (&people, thread.workspace),
                    handle,
                    cx,
                );
                let measured = gated.downgrade();
                ThreadViews {
                    replies: AnyView::from(replies),
                    composer: AnyView::from(gated),
                    composer_height: Rc::new(move |cx| {
                        measured
                            .upgrade()
                            .map_or(Pixels::ZERO, |g| g.read(cx).height(cx))
                    }),
                    also_send: Rc::new(move |on, _, cx| {
                        let _ = also.update(cx, |composer, _| composer.set_also_to_channel(on));
                    }),
                    // Its draft syncs now; quitting with it open syncs it too (the composer's
                    // own quit flush).
                    leave: Rc::new(move |cx| {
                        let _ = gone.update(cx, |composer, cx| composer.open(None, cx));
                    }),
                }
            };
            // A forum post's title and replies as known now (S16): the header keeps them while
            // the forums store doesn't show the post.
            let post = thread
                .root
                .is_none()
                .then(|| session.read(cx).engine().forums().post(thread.thread))
                .flatten()
                .map(PostHead::of);
            let panel = cx.new(|cx| ThreadPanel::new(session, thread, post, close, views, cx));
            let closed = cx.subscribe_in(
                &panel,
                window,
                |shell, _, event: &PanelEvent, window, cx| match event {
                    PanelEvent::Close => shell.set_right_open(false, window, cx),
                },
            );
            self.set_right_content(Some((RightContent::Thread(panel), closed)), cx);
        }
    }

    /// The thread the right panel shows, if it shows one (tests).
    #[must_use]
    pub fn thread_panel(&self) -> Option<&Entity<ThreadPanel>> {
        match &self.right_content {
            Some((RightContent::Thread(panel), _)) => Some(panel),
            _ => None,
        }
    }

    /// The thread's own channel while the right panel is open on it (an OS notification there
    /// isn't posted while the window is active).
    pub(super) fn open_thread_channel(&self, cx: &App) -> Option<ChannelId> {
        self.thread_panel()
            .filter(|_| self.panes.sizes.right_open)
            .map(|panel| panel.read(cx).thread().thread)
    }

    /// ⌘⇧A: the threads inbox.
    pub(super) fn show_threads(&mut self, _: &ShowThreads, _: &mut Window, cx: &mut Context<Self>) {
        self.nav.update(cx, |nav, cx| nav.open(Place::Threads, cx));
    }

    pub(super) fn toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Self::class(window, cx) == SizeClass::Compact {
            let peek = !self.panes.peek;
            self.set_peek(peek, cx);
            if peek {
                self.regions.focus(SIDEBAR, window, cx);
            }
        } else {
            self.panes.sizes.sidebar_collapsed = !self.panes.sizes.sidebar_collapsed;
            self.panes.save(&self.session, cx);
            cx.notify();
        }
    }

    pub(super) fn toggle_right(
        &mut self,
        _: &ToggleRightPanel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = !self.panes.sizes.right_open;
        self.set_right_open(open, window, cx);
        if open {
            // After a full close, what it showed last comes back (owner decision 16).
            self.reopen_last(window, cx);
        }
    }

    /// The rail's open tile was pressed in a compact window.
    pub(super) fn rail_asked(
        &mut self,
        event: &RailEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            RailEvent::ToggleSidebar => self.toggle_sidebar(&ToggleSidebar, window, cx),
        }
    }

    /// Esc: whatever is over the main pane closes. The sidebar gives focus to the main pane;
    /// the right panel gives it back as it does when it closes.
    pub(super) fn dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<Self>) {
        let right_over = self.right.read(cx).placement().is_over();
        if self.panes.peek {
            self.set_peek(false, cx);
            self.regions.focus(MAIN, window, cx);
        } else if right_over {
            self.set_right_open(false, window, cx);
        }
    }

    pub(super) fn resize_sidebar(&mut self, width: Option<Pixels>, cx: &mut Context<Self>) {
        match width {
            Some(w) => {
                self.panes.sizes.sidebar = Some(w);
                self.panes.sizes.sidebar_collapsed = false;
            }
            None => self.panes.sizes.sidebar_collapsed = true,
        }
        cx.notify();
    }

    pub(super) fn resize_right(&mut self, width: Option<Pixels>, cx: &mut Context<Self>) {
        if let Some(w) = width {
            self.panes.sizes.right = Some(w);
            cx.notify();
        }
    }

    /// A drag or a nudge ended: the sizes go to the account's layout.
    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        self.panes.save(&self.session, cx);
    }
}

/// Watches the account's layout for `shell` in `window` ([`Shell::layout_heard`]).
pub(super) fn observe_layout(
    session: &Entity<Session>,
    window: &Window,
    cx: &mut Context<Shell>,
) -> Observed {
    let handle = window.window_handle();
    observe_topic(session, Topic::Layout, cx, move |_, _, cx| {
        let shell = cx.weak_entity();
        // Outside the shell's update, so the window can be had too.
        App::defer(cx, move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                shell.update(cx, |shell, cx| shell.layout_heard(window, cx))
            });
        });
    })
}

pub(super) fn regions(shell: &mut Shell) -> &mut Regions {
    &mut shell.regions
}

/// F6 landed in the hidden sidebar: a compact window opens it over the main pane; a wider one
/// expands it again (saved, as ⌘⇧D would).
pub(super) fn reveal(
    shell: &mut Shell,
    name: &'static str,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    if name != SIDEBAR {
        return;
    }
    if Shell::class(window, cx) == SizeClass::Compact {
        shell.set_peek(true, cx);
    } else {
        shell.panes.sizes.sidebar_collapsed = false;
        shell.panes.save(&shell.session, cx);
        cx.notify();
    }
}

/// Focus went to nothing: what had it was taken away (another workspace opened through
/// [`Nav::open_workspace`], a panel's content replaced) and nothing else took it back. It lands
/// in the pane that held it (where its last focus or entry still is, else its first control),
/// else in the main pane, never on nothing (§11.2). `near`: the closest ancestor of what had
/// focus still drawn, read as focus was lost.
pub(super) fn focus_lost(
    shell: &mut Shell,
    near: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    // Something else gave it a home already (a menu's trigger, a closing pane's fallback).
    if window.focused(cx).is_some_and(|h| h.is_rendered(window)) {
        return;
    }
    let landed = shell.regions.recover(near.as_ref(), MAIN, window, cx);
    if let Some(landed) = landed.filter(|l| l.reveal) {
        reveal(shell, landed.name, window, cx);
    }
}

/// Watches for focus going to nothing ([`focus_lost`]).
pub(super) fn on_focus_lost(window: &mut Window, cx: &mut Context<Shell>) -> Subscription {
    cx.on_focus_lost(window, |_, window, cx| {
        // Only while the listeners run; acted on once they have (another may move it).
        let near = window.focus_lost_restore_target(cx);
        cx.defer_in(window, move |shell, window, cx| {
            focus_lost(shell, near, window, cx);
        });
    })
}

/// The OS notifications this window answers (S10), and where answering one goes: the window
/// comes forward where it happened (a summary: the Inbox; a thread's: its channel, the thread
/// in the right panel).
pub(super) fn alerts(
    session: &Entity<Session>,
    nav: &Entity<Nav>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> (Entity<Alerts>, Subscription) {
    let alerts = {
        let (handle, nav) = (window.window_handle(), nav.downgrade());
        let me = cx.weak_entity();
        let focused: Focused = Rc::new(move |cx: &App| {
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
        let thread = target.and_then(|t| right_panel::thread_of(t, &shell.session, cx));
        if let Some(thread) = thread {
            shell.open_thread(thread, window, cx);
        }
    });
    (alerts, alerted)
}
