//! Alerts from someone whose name isn't known here yet (G157): the engine has asked for it (one
//! request for everyone asked for together), and the alert waits so that its title says who.
//! It waits [`PATIENCE`] at most, by one timer for the oldest, and then says where it happened
//! instead: an alert late is worse than one without a name, and it never says "Someone".

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui::{Context, Task};
use kizuna_client_core::backend::Alert;
use kizuna_client_view::inbox::notice::awaits_name;

use super::{Alerts, KEPT};

/// How long an alert waits for its name.
pub(super) const PATIENCE: Duration = Duration::from_secs(4);

/// The alerts waiting, oldest first.
#[derive(Default)]
pub(super) struct Held {
    alerts: VecDeque<(Alert, Instant)>,
    /// Runs while any waits.
    timer: Option<Task<()>>,
}

impl Held {
    pub(super) fn clear(&mut self) {
        self.alerts.clear();
        self.timer = None;
    }
}

impl Alerts {
    /// Holds `alert` for its name. Past [`KEPT`] the oldest is shown as it is.
    pub(super) fn hold(&mut self, alert: Alert, cx: &mut Context<Self>) {
        let until = cx.background_executor().now() + PATIENCE;
        self.held.alerts.push_back((alert, until));
        if self.held.alerts.len() > KEPT
            && let Some((oldest, _)) = self.held.alerts.pop_front()
        {
            self.tell(&oldest, cx);
        }
        self.wait(cx);
    }

    /// Names came in (or won't): the alerts that waited for them are shown, in order.
    pub(super) fn names_came(&mut self, cx: &mut Context<Self>) {
        let ready: Vec<Alert> = {
            let engine = self.session.read(cx).engine();
            let (waiting, ready) = std::mem::take(&mut self.held.alerts)
                .into_iter()
                .partition(|(alert, _)| awaits_name(engine, alert));
            self.held.alerts = waiting;
            ready.into_iter().map(|(alert, _)| alert).collect()
        };
        for alert in &ready {
            self.tell(alert, cx);
        }
        if self.held.alerts.is_empty() {
            self.held.timer = None;
        }
    }

    /// One timer, for the oldest alert waiting.
    fn wait(&mut self, cx: &mut Context<Self>) {
        if self.held.timer.is_some() {
            return;
        }
        self.held.timer = Some(cx.spawn(async move |alerts, cx| {
            loop {
                let Ok(Some(until)) =
                    alerts.read_with(cx, |a, _| a.held.alerts.front().map(|(_, until)| *until))
                else {
                    break;
                };
                let executor = cx.background_executor().clone();
                let left = until.saturating_duration_since(executor.now());
                executor.timer(left).await;
                if alerts.update(cx, |a, cx| a.out_of_patience(cx)).is_err() {
                    break;
                }
            }
            // (The task ends itself: the next alert held starts another.)
            let _ = alerts.update(cx, |a, _| {
                if let Some(done) = a.held.timer.take() {
                    done.detach();
                }
            });
        }));
    }

    /// The alerts that waited long enough are shown without the name.
    fn out_of_patience(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        while let Some((_, until)) = self.held.alerts.front() {
            if *until > now {
                return;
            }
            if let Some((alert, _)) = self.held.alerts.pop_front() {
                self.tell(&alert, cx);
            }
        }
    }
}
