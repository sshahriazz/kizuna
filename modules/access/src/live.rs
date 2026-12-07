//! What this node knows that SpiceDB may not have yet, shared by the store
//! (at commit), the relay (when SpiceDB has a change), the Watch loop and
//! the authorizer:
//!
//! - **revocations not yet in SpiceDB** per aggregate: whoever they affect
//!   is denied there until the relay has applied them (docs/03 §5.3 step 2);
//! - an **epoch** per aggregate and one for everything, part of every
//!   decision-cache key: bumping one makes the decisions cached under it
//!   unreachable, so a check that was answered before a change can never be
//!   cached after it;
//! - the **ZedToken** of each aggregate's last applied change, for
//!   `at_least_as_fresh` reads (step 4);
//! - when **Watch last said it had passed on every change** (a checkpoint):
//!   a cached decision whose epochs haven't moved is still right as of
//!   then, so while Watch keeps up decisions are kept without asking again
//!   ([`crate::Authorizer`]);
//! - the **last change committed and applied** per aggregate (here), so
//!   a hint that permissions changed can wait for SpiceDB to have it
//!   ([`crate::Access::settled`]);
//! - **when relationships end**: SpiceDB stops counting a relationship at
//!   its end without any Watch event, so each end moves its aggregate's
//!   epoch here, [`END_MARGIN`] after it and once more [`SETTLE`] after it
//!   (2026-12-06, `contracts/authz/tests/spicedb.rs`: SpiceDB stopped
//!   counting one 16–37 ms after its end, in memory and on Postgres).
//!
//! Plain data under a mutex that is never held across an `.await`.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::Notify;
use uuid::Uuid;

/// How long after a relationship's end its aggregate's decisions are
/// dropped (clocks: this node's and SpiceDB's may differ a little).
pub const END_MARGIN: Duration = Duration::from_secs(1);

/// They are dropped once more this long after the end, in case SpiceDB
/// still answered from before it (its revisions are quantized, 5 s by
/// default).
pub const SETTLE: Duration = Duration::from_secs(15);

/// Milliseconds since the Unix epoch, now.
pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Who a revocation affects in its aggregate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// One person (their role, grant, access, ban, timeout or mute).
    Principal(Uuid),
    /// Possibly anyone there (a role's grant or access, a deleted role).
    Everyone,
}

/// A committed change the relay hasn't applied yet; see [`crate::outbox::record`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "pass it to Access::committed after the transaction commits"]
pub struct Pending {
    pub aggregate: Uuid,
    pub seq: i64,
    pub revokes: Vec<Scope>,
}

#[derive(Default)]
struct Inner {
    everything: u64,
    epochs: HashMap<Uuid, u64>,
    revoked: HashMap<Uuid, Vec<(i64, Scope)>>,
    tokens: HashMap<Uuid, String>,
    /// The newest revision Watch reported, for aggregates with no token of
    /// their own since.
    newest: Option<String>,
    /// When Watch last reached a checkpoint (every change up to then seen).
    caught_up: Option<Instant>,
    /// The last change committed here, and the last the relay applied, per
    /// aggregate.
    committed: HashMap<Uuid, i64>,
    applied: HashMap<Uuid, i64>,
    /// When (ms since the epoch) the decisions of an aggregate are dropped
    /// because a relationship there ends; `None`: everywhere.
    ends: HashMap<Option<Uuid>, BTreeSet<i64>>,
}

impl Inner {
    /// Moves the epochs whose ends have come by `now_ms`.
    fn pass_ends(&mut self, scope: Option<Uuid>, now_ms: i64) {
        let Some(marks) = self.ends.get_mut(&scope) else {
            return;
        };
        if marks.first().is_none_or(|first| *first > now_ms) {
            return;
        }
        *marks = marks.split_off(&(now_ms + 1));
        if marks.is_empty() {
            self.ends.remove(&scope);
        }
        match scope {
            Some(aggregate) => *self.epochs.entry(aggregate).or_default() += 1,
            None => self.everything += 1,
        }
    }
}

#[derive(Default)]
pub struct Live {
    inner: Mutex<Inner>,
    /// Changes committed before this process ran are known (see
    /// [`Live::unapplied`]); until then nothing is allowed.
    seeded: AtomicBool,
    /// Wakes the relay after a commit.
    pub(crate) wake: Notify,
    /// Wakes those waiting for the relay after it applies a change.
    pub(crate) settled: Notify,
}

impl Live {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A transaction with relationship changes committed.
    pub fn committed(&self, pending: &Pending) {
        {
            let mut s = self.lock();
            if !pending.revokes.is_empty() {
                let list = s.revoked.entry(pending.aggregate).or_default();
                list.extend(pending.revokes.iter().map(|r| (pending.seq, *r)));
            }
            *s.epochs.entry(pending.aggregate).or_default() += 1;
            if pending.seq > 0 {
                let last = s.committed.entry(pending.aggregate).or_default();
                *last = (*last).max(pending.seq);
            }
        }
        self.wake.notify_one();
    }

    /// At start: changes committed before this process ran, not applied
    /// yet. Everyone there is denied until the relay has them.
    pub(crate) fn seed(&self, unapplied: &[(Uuid, i64)]) {
        let mut s = self.lock();
        for (aggregate, last_seq) in unapplied {
            s.revoked
                .entry(*aggregate)
                .or_default()
                .push((*last_seq, Scope::Everyone));
        }
        self.seeded.store(true, Ordering::Release);
    }

    pub(crate) fn seeded(&self) -> bool {
        self.seeded.load(Ordering::Acquire)
    }

    /// The relay applied `aggregate`'s changes up to `seq`; SpiceDB is at
    /// `token`.
    pub(crate) fn applied(&self, aggregate: Uuid, seq: i64, token: Option<String>) {
        let mut s = self.lock();
        if let Some(list) = s.revoked.get_mut(&aggregate) {
            list.retain(|(at, _)| *at > seq);
            if list.is_empty() {
                s.revoked.remove(&aggregate);
            }
        }
        if let Some(token) = token {
            s.tokens.insert(aggregate, token);
        }
        *s.epochs.entry(aggregate).or_default() += 1;
        let last = s.applied.entry(aggregate).or_default();
        *last = (*last).max(seq);
        drop(s);
        self.settled.notify_waiters();
    }

    /// The last change to `aggregate` committed here.
    pub(crate) fn last_committed(&self, aggregate: Uuid) -> i64 {
        self.lock().committed.get(&aggregate).copied().unwrap_or(0)
    }

    /// Whether the relay has applied `aggregate`'s changes up to `seq`.
    pub(crate) fn applied_up_to(&self, aggregate: Uuid, seq: i64) -> bool {
        self.lock().applied.get(&aggregate).copied().unwrap_or(0) >= seq
    }

    /// Something in `aggregate` changed in SpiceDB, as of `token` (Watch).
    /// Reads there are at least that fresh from now on, so an answer from
    /// before the change can't be cached again.
    pub(crate) fn changed(&self, aggregate: Uuid, token: Option<String>) {
        let mut s = self.lock();
        *s.epochs.entry(aggregate).or_default() += 1;
        if let Some(token) = token {
            s.tokens.insert(aggregate, token);
        }
    }

    /// Anything may have changed, as of `token` (Watch on a role or a
    /// channel, a Watch gap): every cached decision goes, and every read is
    /// at least that fresh.
    pub(crate) fn changed_everywhere(&self, token: Option<String>) {
        let mut s = self.lock();
        s.everything += 1;
        if let Some(token) = token {
            s.tokens.clear();
            s.newest = Some(token);
        }
    }

    /// Whether a revocation not yet in SpiceDB affects `principal` there.
    pub(crate) fn revoked(&self, aggregate: Uuid, principal: Uuid) -> bool {
        self.lock().revoked.get(&aggregate).is_some_and(|list| {
            list.iter().any(|(_, scope)| match scope {
                Scope::Everyone => true,
                Scope::Principal(p) => *p == principal,
            })
        })
    }

    /// The epochs a decision about `aggregate` is cached under now (moved
    /// first by any end that has come).
    pub(crate) fn epochs(&self, aggregate: Uuid) -> (u64, u64) {
        let mut s = self.lock();
        if !s.ends.is_empty() {
            let now = now_ms();
            s.pass_ends(None, now);
            s.pass_ends(Some(aggregate), now);
        }
        (s.everything, s.epochs.get(&aggregate).copied().unwrap_or(0))
    }

    /// A relationship in `aggregate` (`None`: one whose aggregate isn't
    /// known) ends at `end_ms`: its decisions are dropped then. Marks
    /// already past count at the next check (or sweep), then go.
    pub(crate) fn ends_at(&self, aggregate: Option<Uuid>, end_ms: i64) {
        let margin = |d: Duration| i64::try_from(d.as_millis()).unwrap_or(i64::MAX);
        let mut s = self.lock();
        let marks = s.ends.entry(aggregate).or_default();
        marks.insert(end_ms.saturating_add(margin(END_MARGIN)));
        marks.insert(end_ms.saturating_add(margin(SETTLE)));
    }

    /// Moves every epoch whose end has come, so marks don't wait for a
    /// check there (the Watch loop calls it).
    pub(crate) fn pass_all_ends(&self) {
        let now = now_ms();
        let mut s = self.lock();
        let scopes: Vec<Option<Uuid>> = s.ends.keys().copied().collect();
        for scope in scopes {
            s.pass_ends(scope, now);
        }
    }

    /// Watch reached a checkpoint now: nothing changed up to here that it
    /// hasn't passed on.
    pub(crate) fn caught_up(&self) {
        self.lock().caught_up = Some(Instant::now());
    }

    /// When Watch last reached a checkpoint.
    pub(crate) fn caught_up_at(&self) -> Option<Instant> {
        self.lock().caught_up
    }

    /// SpiceDB's revision after `aggregate`'s last applied change.
    pub(crate) fn token(&self, aggregate: Uuid) -> Option<String> {
        let s = self.lock();
        s.tokens.get(&aggregate).or(s.newest.as_ref()).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_end_moves_its_aggregate_s_epoch_at_each_mark_then_is_forgotten() {
        let live = Live::default();
        let (ws, other) = (Uuid::now_v7(), Uuid::now_v7());
        let margin = i64::try_from(END_MARGIN.as_millis()).unwrap();
        let settle = i64::try_from(SETTLE.as_millis()).unwrap();
        let (before, other_before) = (live.epochs(ws), live.epochs(other));
        // Its first mark has passed; its second hasn't.
        live.ends_at(Some(ws), now_ms() - margin - 10);
        let after = live.epochs(ws);
        assert_ne!(after, before, "moved at the first mark");
        assert_eq!(live.epochs(ws), after, "once");
        assert_eq!(live.epochs(other), other_before, "only there");
        assert_eq!(
            live.lock().ends[&Some(ws)].len(),
            1,
            "the second mark waits"
        );
        // Both marks passed: moved once, then nothing is kept.
        live.ends_at(Some(other), now_ms() - settle - 10);
        assert_ne!(live.epochs(other), other_before, "moved");
        assert!(
            !live.lock().ends.contains_key(&Some(other)),
            "nothing to wait for"
        );
        live.lock().ends.insert(Some(ws), [now_ms() - 1].into());
        live.pass_all_ends();
        assert_ne!(live.epochs(ws), after, "moved by the sweep");
        assert!(live.lock().ends.is_empty());
    }

    #[test]
    fn an_end_that_can_t_be_placed_moves_everything() {
        let live = Live::default();
        let ws = Uuid::now_v7();
        let before = live.epochs(ws);
        let margin = i64::try_from(END_MARGIN.as_millis()).unwrap();
        live.ends_at(None, now_ms() - margin - 10);
        assert_ne!(live.epochs(ws), before);
    }

    #[test]
    fn settling_follows_the_last_change_committed() {
        let live = Live::default();
        let ws = Uuid::now_v7();
        assert!(
            live.applied_up_to(ws, live.last_committed(ws)),
            "nothing yet"
        );
        live.committed(&Pending {
            aggregate: ws,
            seq: 3,
            revokes: Vec::new(),
        });
        assert_eq!(live.last_committed(ws), 3);
        live.applied(ws, 2, None);
        assert!(!live.applied_up_to(ws, 3));
        live.applied(ws, 3, None);
        assert!(live.applied_up_to(ws, 3));
        // No changes (seq 0) leave it as it was.
        live.committed(&Pending {
            aggregate: ws,
            seq: 0,
            revokes: Vec::new(),
        });
        assert_eq!(live.last_committed(ws), 3);
    }

    #[test]
    fn a_revocation_denies_until_applied() {
        let live = Live::default();
        let (ws, lina, omar) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let before = live.epochs(ws);
        live.committed(&Pending {
            aggregate: ws,
            seq: 3,
            revokes: vec![Scope::Principal(lina)],
        });
        assert_ne!(
            live.epochs(ws),
            before,
            "cached decisions there are dropped"
        );
        assert!(live.revoked(ws, lina));
        assert!(!live.revoked(ws, omar));
        assert!(
            !live.revoked(Uuid::now_v7(), lina),
            "other workspaces untouched"
        );
        live.applied(ws, 2, None);
        assert!(live.revoked(ws, lina), "seq 3 isn't applied yet");
        live.applied(ws, 3, Some("t3".into()));
        assert!(!live.revoked(ws, lina));
        assert_eq!(live.token(ws).as_deref(), Some("t3"));
    }

    #[test]
    fn after_a_watch_event_reads_are_at_least_that_fresh() {
        let live = Live::default();
        let (ws, other) = (Uuid::now_v7(), Uuid::now_v7());
        live.applied(ws, 1, Some("t1".into()));
        live.changed(ws, Some("t2".into()));
        assert_eq!(live.token(ws).as_deref(), Some("t2"));
        assert_eq!(live.token(other), None);
        let before = live.epochs(other);
        live.changed_everywhere(Some("t9".into()));
        assert_ne!(live.epochs(other), before);
        assert_eq!(live.token(ws).as_deref(), Some("t9"));
        assert_eq!(live.token(other).as_deref(), Some("t9"));
    }

    #[test]
    fn a_group_change_denies_everyone_there() {
        let live = Live::default();
        let ws = Uuid::now_v7();
        live.committed(&Pending {
            aggregate: ws,
            seq: 1,
            revokes: vec![Scope::Everyone],
        });
        assert!(live.revoked(ws, Uuid::now_v7()));
    }
}
