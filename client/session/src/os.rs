//! Following the OS (plan step C5.2): the computer's sleep and wake, and
//! its network, handed to the engine as [`Intent::Lifecycle`].
//!
//! - **Sleep and wake** come from GPUI 0.3.16 (`App::on_system_sleep`,
//!   `App::on_system_wake`): on macOS AppKit's
//!   `NSWorkspaceWillSleepNotification` (run on the main queue before the
//!   computer sleeps) and `NSWorkspaceDidWakeNotification`; on Windows
//!   `WM_POWERBROADCAST`; on Linux logind's `PrepareForSleep`.
//! - **The network:** `kizuna_client_host_native::network`'s look at the
//!   route, every [`PROBE_EVERY`] on the background executor, for a live
//!   session only (the simulation has no network to lose).
//!
//! The app calls [`Session::follow_os`] once at launch (S1). Tests don't:
//! a test machine's sleep or network never reaches them, and they hand
//! the engine changes themselves ([`Session::lifecycle`]).
//!
//! macOS first: on Windows and Linux the same code runs (GPUI reports
//! their sleep and wake, and the probe is plain `std`), not yet tried
//! there (V4.6).

use gpui::{Context, Subscription, Task};
use kizuna_client_core::backend::Lifecycle;
use kizuna_client_engine::{Intent, Outcome};
use kizuna_client_host_native::network::{PROBE_EVERY, Route, RouteWatch};

use crate::Session;

/// What follows the OS for the session; dropped with it.
pub(crate) struct Following {
    _sleep: Subscription,
    _wake: Subscription,
    /// Looks at the route (live sessions).
    network: Option<Task<()>>,
}

impl Session {
    /// The computer sleeps or wakes, or its network changed: hands the
    /// engine `change` now (what the OS observers call). False if it
    /// changed nothing (asleep already; a network change while asleep).
    pub fn lifecycle(&mut self, change: Lifecycle, cx: &mut Context<Self>) -> bool {
        self.handle(Intent::Lifecycle(change), cx) != Outcome::Unchanged
    }

    /// Follows this computer's sleep, wake and network from now on, for as
    /// long as the session lives (see the module docs). The app calls it
    /// once at launch; again does nothing.
    pub fn follow_os(&mut self, cx: &mut Context<Self>) {
        self.follow(Route::now, cx);
    }

    /// Following the OS ([`Session::follow_os`]).
    #[must_use]
    pub fn follows_os(&self) -> bool {
        self.os.is_some()
    }

    /// Looking at the network too: following the OS in a live session.
    #[must_use]
    pub fn watches_network(&self) -> bool {
        self.os.as_ref().is_some_and(|os| os.network.is_some())
    }

    /// [`Session::follow_os`], looking at the route with `probe`.
    pub(crate) fn follow(&mut self, probe: fn() -> Route, cx: &mut Context<Self>) {
        if self.os.is_some() {
            return;
        }
        let asleep = cx.weak_entity();
        let sleep = cx.on_system_sleep(move |cx| {
            let _ = asleep.update(cx, |s, cx| s.lifecycle(Lifecycle::Suspend, cx));
        });
        let awake = cx.weak_entity();
        let wake = cx.on_system_wake(move |cx| {
            let _ = awake.update(cx, |s, cx| s.lifecycle(Lifecycle::Resume, cx));
        });
        let network = self.engine.is_live().then(|| watch_network(probe, cx));
        self.os = Some(Following {
            _sleep: sleep,
            _wake: wake,
            network,
        });
    }
}

/// Looks at the route with `probe` now and every [`PROBE_EVERY`]; each
/// new one is a network change for the engine.
fn watch_network(probe: fn() -> Route, cx: &mut Context<Session>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let mut watch = RouteWatch::default();
        loop {
            let route = cx.background_executor().spawn(async move { probe() }).await;
            if watch.changed(route)
                && this
                    .update(cx, |s, cx| s.lifecycle(Lifecycle::NetworkChanged, cx))
                    .is_err()
            {
                return;
            }
            cx.background_executor().timer(PROBE_EVERY).await;
        }
    })
}
