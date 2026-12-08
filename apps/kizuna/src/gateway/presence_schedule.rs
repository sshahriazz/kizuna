//! The do not disturb schedule as presence (follow-up of slice 13.3;
//! docs/02 §9.8, §9.50): while inside their schedule, others see the
//! person as do not disturb, and after it as they chose.
//!
//! - **By a timer on this node** ([`ScheduleClock`], kernel task
//!   `gateway.dnd_schedule`): for the people connected here it keeps their
//!   schedule's next edge (a window's start or end, laid out in the
//!   schedule's time zone by the database) and sleeps until the earliest;
//!   at an edge it asks again about those due and flips their presence
//!   ([`Presence::set_scheduled`]). Nothing stored: presence is in memory
//!   (8.1).
//! - **Woken** ([`Wake`]) when someone comes online here and when someone
//!   keeps a schedule; on a (re)start it asks about everyone connected.
//! - **Never over a choice:** a do not disturb the person chose themselves
//!   wins (its own end shows), and only that one silences alerts at
//!   delivery; the schedule's are the alert decision's (held and
//!   summarised, [`crate::workspaces`]).
//!
//! One timer per node (one node for now); once clustered each node does
//! its own connections (15.5).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use kizuna_kernel::{LongLived, Pace};
use kizuna_module_readstate::Window;
use tokio::sync::Notify;
use uuid::Uuid;

use super::{Presence, now_ms};
use crate::workspaces::Workspaces;

/// How long the timer sleeps with no edge ahead (it is woken anyway).
const IDLE: Duration = Duration::from_secs(3600);
/// After a failed read, when to ask about those people again.
const RETRY: Duration = Duration::from_secs(5);
/// People asked about in one read.
const CHUNK: usize = 1000;

/// Whom the timer should ask about now.
#[derive(Default)]
pub struct Wake {
    pending: Mutex<HashSet<Uuid>>,
    notify: Notify,
}

impl Wake {
    /// `who`'s schedule should be worked out again.
    pub fn ask(&self, who: Uuid) {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(who);
        self.notify.notify_one();
    }

    fn take(&self) -> Vec<Uuid> {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain()
            .collect()
    }
}

impl Presence {
    /// `who` kept a schedule: their presence follows it from now.
    pub fn schedule_changed(&self, who: Uuid) {
        self.wake.ask(who);
    }

    /// Shows each of `people` inside their schedule until a time (Unix ms;
    /// 0: never ends), or not inside it (`None`); tells whoever watches
    /// what changed. One lock for them all.
    pub fn set_scheduled(&self, people: &[(Uuid, Option<i64>)]) {
        let (live, _) = self.sessions.live();
        let (now, ms) = (Instant::now(), now_ms());
        let mut state = self.state();
        let mut told = Vec::new();
        for (who, until) in people {
            match state.people.get_mut(who) {
                Some(p) => p.scheduled = *until,
                None if until.is_some() => {
                    state.people.entry(*who).or_default().scheduled = *until;
                }
                None => continue,
            }
            let theirs = live.get(who).map_or(&[][..], Vec::as_slice);
            told.extend(state.refresh(*who, theirs, now, ms));
        }
        drop(state);
        self.tell(told, Uuid::nil());
    }

    /// Whether `who` has a connection here.
    #[must_use]
    pub fn is_here(&self, who: Uuid) -> bool {
        !self.sessions.live_connections(who).is_empty()
    }

    fn people_here(&self) -> Vec<Uuid> {
        self.sessions.live().0.into_keys().collect()
    }
}

/// The next schedule edge of each person connected here.
pub struct Edges {
    presence: Presence,
    next: HashMap<Uuid, i64>,
}

impl Edges {
    #[must_use]
    pub fn new(presence: Presence) -> Self {
        Self {
            presence,
            next: HashMap::new(),
        }
    }

    /// Shows `people` as their `windows` (each one's current or next, as
    /// the database lays it out; none: no schedule on) put them at
    /// `at_ms`, and keeps the next edge of those connected here.
    pub fn apply(&mut self, people: &[Uuid], windows: &HashMap<Uuid, Window>, at_ms: i64) {
        let mut shown = Vec::with_capacity(people.len());
        for who in people {
            let (until, edge) = match windows.get(who) {
                Some(w) if w.starts_ms <= at_ms => {
                    let until = if w.ends_ms == i64::MAX { 0 } else { w.ends_ms };
                    (Some(until), w.ends_ms)
                }
                Some(w) => (None, w.starts_ms),
                None => (None, i64::MAX),
            };
            shown.push((*who, until));
            if edge != i64::MAX && self.presence.is_here(*who) {
                self.next.insert(*who, edge);
            } else {
                self.next.remove(who);
            }
        }
        self.presence.set_scheduled(&shown);
    }

    /// The earliest edge kept.
    fn earliest(&self) -> Option<i64> {
        self.next.values().min().copied()
    }

    /// Those whose edge is at or before `at_ms` (no longer kept).
    fn due(&mut self, at_ms: i64) -> Vec<Uuid> {
        let due: Vec<Uuid> = self
            .next
            .iter()
            .filter(|(_, edge)| **edge <= at_ms)
            .map(|(who, _)| *who)
            .collect();
        for who in &due {
            self.next.remove(who);
        }
        due
    }
}

/// The timer ([`Edges`] and whom to ask about), a supervised task.
pub struct ScheduleClock {
    edges: Edges,
    workspaces: Workspaces,
    wake: Arc<Wake>,
    /// Ask about everyone here first (a start or a restart).
    fresh: bool,
}

impl ScheduleClock {
    #[must_use]
    pub fn new(presence: Presence, workspaces: Workspaces) -> Self {
        Self {
            wake: presence.wake.clone(),
            edges: Edges::new(presence),
            workspaces,
            fresh: true,
        }
    }

    async fn pass(&mut self, people: &[Uuid], at_ms: i64) -> Result<(), String> {
        for chunk in people.chunks(CHUNK) {
            let windows = self
                .workspaces
                .schedule_windows(chunk, at_ms)
                .await
                .map_err(|e| e.to_string())?;
            self.edges.apply(chunk, &windows, at_ms);
        }
        Ok(())
    }
}

impl LongLived for ScheduleClock {
    async fn step(&mut self) -> Pace {
        if !self.fresh {
            let sleep = self.edges.earliest().map_or(IDLE, |edge| {
                Duration::from_millis(u64::try_from(edge - now_ms()).unwrap_or(0))
            });
            tokio::select! {
                () = tokio::time::sleep(sleep) => {}
                () = self.wake.notify.notified() => {}
            }
        }
        let now = now_ms();
        let mut people: HashSet<Uuid> = self.wake.take().into_iter().collect();
        if std::mem::take(&mut self.fresh) {
            people.extend(self.edges.presence.people_here());
        }
        people.extend(self.edges.due(now));
        if people.is_empty() {
            return Pace::Now;
        }
        let people: Vec<Uuid> = people.into_iter().collect();
        match self.pass(&people, now).await {
            Ok(()) => Pace::Now,
            Err(e) => {
                tracing::warn!(error = %e, people = people.len(), "do not disturb schedules not readable: asking again");
                for who in people {
                    self.wake.ask(who);
                }
                Pace::After(RETRY)
            }
        }
    }
}

#[cfg(test)]
#[path = "presence_schedule_tests.rs"]
mod tests;
