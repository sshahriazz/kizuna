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
//!   `at_least_as_fresh` reads (step 4).
//!
//! Plain data under a mutex that is never held across an `.await`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;
use uuid::Uuid;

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
}

#[derive(Default)]
pub struct Live {
    inner: Mutex<Inner>,
    /// Changes committed before this process ran are known (see
    /// [`Live::unapplied`]); until then nothing is allowed.
    seeded: AtomicBool,
    /// Wakes the relay after a commit.
    pub(crate) wake: Notify,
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

    /// The epochs a decision about `aggregate` is cached under now.
    pub(crate) fn epochs(&self, aggregate: Uuid) -> (u64, u64) {
        let s = self.lock();
        (s.everything, s.epochs.get(&aggregate).copied().unwrap_or(0))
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
