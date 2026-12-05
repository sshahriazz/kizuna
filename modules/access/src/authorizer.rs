//! Permission decisions (docs/02 §12.6, ADR 028): one SpiceDB call answers
//! everything a person may do on one workspace or channel, cached per
//! (principal, workspace or channel), so sending, typing and reading never
//! call SpiceDB.
//!
//! - **Watch keeps decisions** (docs/02 §12.6, owner decision 2026-12-06).
//!   Every change moves an epoch in the decision's key (`Live`): a commit
//!   here, the relay applying it, a Watch event (from any node, the
//!   reconcile, the rebuild), and a relationship's end (SpiceDB stops
//!   counting it without an event; `Live::ends_at`). So a cached decision
//!   whose key still matches is right as of the last time Watch reached a
//!   checkpoint, and it is used without asking SpiceDB again while Watch
//!   keeps reaching them, up to [`CacheConfig::settled`] (10 min) as a
//!   safety net. Re-asking every decision every 30 s instead sent SpiceDB
//!   ~370 checks a second at 5,000 connections (6.1's CI load test), more
//!   than it could answer there, and far more than the 0.3 CPU it has on
//!   the Dokploy server.
//! - When Watch goes quiet (the stream dropped or stalled; or SpiceDB's
//!   in-memory datastore, which sends no checkpoints while idle), a
//!   decision is fresh for [`CacheConfig::fresh`] (30 s) after it was last
//!   known right, as before.
//! - Freshness is shortened by up to a fifth, spread by key, so decisions
//!   filled together don't expire together; and one used in the last
//!   quarter of its freshness is refreshed in the background while the
//!   cached answer still serves, so a busy decision never expires in the
//!   request path (6.1: expiries in step sent SpiceDB bursts that took p99
//!   to ~500 ms).
//! - A revocation committed here but not yet in SpiceDB denies at once
//!   (`live`).
//! - **Fail closed:** if SpiceDB can't answer, a cached decision last known
//!   right within the maximum age still serves; anything else is denied. While
//!   SpiceDB is failing (a call failed in the last [`DEGRADED_FOR`] and none
//!   has answered since), such a decision serves at once, refreshed in the
//!   background, instead of each request waiting for the call to fail
//!   first (6.1's CI load test: with SpiceDB slow, every delivery past
//!   freshness waited out the 500 ms timeout). The same holds for one
//!   decision whose own refresh is under way, or failed in the last
//!   [`DEGRADED_FOR`]: an overloaded SpiceDB answers some calls and fails
//!   others, so "failing" can't be judged only as a whole (the CI test's
//!   second run: a third of calls timed out, every answer ended the
//!   degraded state, and deliveries past freshness still waited, p99 1.1 s).
//!   Healthy, nothing changes.
//!   The failures are logged at most once per [`LOG_EVERY`], with a count
//!   (that test logged 800,000 lines, one per check, on the server's one
//!   CPU); the decisions' sources are counted in the metrics.

use std::collections::HashSet;
use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use kizuna_contract_authz::{Capability, ChannelPermission};
use moka::sync::Cache;
use uuid::Uuid;

use crate::live::Live;
use crate::spicedb::Checker;
use crate::{Question, Resource, metrics};

/// How long after a failed SpiceDB call cached decisions serve at once
/// (unless a call answers sooner).
pub const DEGRADED_FOR: Duration = Duration::from_secs(10);

/// At most one "SpiceDB didn't answer" log line this often.
pub const LOG_EVERY: Duration = Duration::from_secs(10);

/// How long decisions are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheConfig {
    /// Used without asking SpiceDB for this long after Watch last caught up
    /// (or after it was asked, if later): so while Watch keeps up a decision
    /// lasts, and once it goes quiet this is how long it's trusted.
    pub fresh: Duration,
    /// Asked again after this long however well Watch keeps up: a safety
    /// net, not how changes arrive (owner decision 2026-12-06).
    pub settled: Duration,
    /// Served while SpiceDB can't answer, up to this long after it was last
    /// known right; then denied.
    pub max_age: Duration,
    /// Decisions kept (least recently used go first).
    pub capacity: u64,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            fresh: Duration::from_secs(30),
            settled: Duration::from_secs(600),
            max_age: Duration::from_secs(300),
            capacity: 100_000,
        }
    }
}

/// Where an answer came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A fresh cached decision.
    Cache,
    /// SpiceDB, just now.
    SpiceDb,
    /// SpiceDB couldn't answer; a cached decision within the maximum age.
    Stale,
    /// A revocation committed here and not yet in SpiceDB: denied.
    Revoked,
    /// SpiceDB couldn't answer and nothing was cached: denied.
    Unavailable,
}

impl Source {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cache => "cache",
            Self::SpiceDb => "spicedb",
            Self::Stale => "stale",
            Self::Revoked => "revoked",
            Self::Unavailable => "unavailable",
        }
    }
}

/// Everything one person may do on one workspace or channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    allowed: u16,
    pub source: Source,
}

impl Decision {
    /// For a workspace: may they use `capability`.
    #[must_use]
    pub fn can(self, capability: Capability) -> bool {
        Capability::ALL
            .iter()
            .position(|c| *c == capability)
            .is_some_and(|i| self.allowed & (1 << i) != 0)
    }

    /// For a channel: may they `permission` there.
    #[must_use]
    pub fn allows(self, permission: ChannelPermission) -> bool {
        ChannelPermission::ALL
            .iter()
            .position(|p| *p == permission)
            .is_some_and(|i| self.allowed & (1 << i) != 0)
    }

    /// The capabilities (workspace) granted.
    #[must_use]
    pub fn capabilities(self) -> Vec<Capability> {
        Capability::ALL
            .into_iter()
            .filter(|c| self.can(*c))
            .collect()
    }

    /// The permissions (channel) granted.
    #[must_use]
    pub fn permissions(self) -> Vec<ChannelPermission> {
        ChannelPermission::ALL
            .into_iter()
            .filter(|p| self.allows(*p))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    principal: Uuid,
    resource: Resource,
    everything: u64,
    epoch: u64,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    allowed: u16,
    /// When SpiceDB was asked.
    at: Instant,
}

/// How a cached decision stands now.
#[derive(Debug, Clone, Copy)]
struct Standing {
    /// Since it was last known right: asked, or Watch caught up since.
    age: Duration,
    /// Since SpiceDB was asked.
    asked: Duration,
}

/// Answers permission questions; cheap to clone.
#[derive(Clone)]
pub struct Authorizer {
    checker: Arc<dyn Checker>,
    live: Arc<Live>,
    cache: Cache<Key, Entry>,
    config: CacheConfig,
    /// Keys being refreshed in the background (one refresh each at a time).
    refreshing: Arc<Mutex<HashSet<Key>>>,
    /// When the last SpiceDB call failed, until one answers again.
    failed_at: Arc<Mutex<Option<Instant>>>,
    /// Keys whose last background refresh failed (forgotten after
    /// [`DEGRADED_FOR`], or when one answers).
    refresh_failed: Cache<Key, ()>,
    failures: Arc<Mutex<FailureLog>>,
}

/// Counts failures between log lines (one line per [`LOG_EVERY`]).
#[derive(Debug, Default)]
struct FailureLog {
    logged_at: Option<Instant>,
    unlogged: u64,
}

impl FailureLog {
    /// One more failure at `now`: the count to log now, if a line is due.
    fn record(&mut self, now: Instant) -> Option<u64> {
        self.unlogged += 1;
        if self
            .logged_at
            .is_some_and(|at| now.duration_since(at) < LOG_EVERY)
        {
            return None;
        }
        self.logged_at = Some(now);
        Some(std::mem::take(&mut self.unlogged))
    }
}

impl Authorizer {
    pub(crate) fn new(checker: Arc<dyn Checker>, live: Arc<Live>, config: CacheConfig) -> Self {
        Self {
            checker,
            live,
            cache: Cache::builder()
                .max_capacity(config.capacity)
                // Kept while it may still serve: fresh up to `settled` since
                // asked, then stale up to `max_age` since last known right.
                .time_to_live(config.settled.max(config.fresh) + config.max_age)
                .build(),
            refresh_failed: Cache::builder()
                .max_capacity(config.capacity)
                .time_to_live(DEGRADED_FOR)
                .build(),
            config,
            refreshing: Arc::default(),
            failed_at: Arc::default(),
            failures: Arc::default(),
        }
    }

    /// A SpiceDB call failed: cached decisions serve at once for a while,
    /// and a log line goes out if one is due.
    fn failed(&self, error: &str) {
        let now = Instant::now();
        *self
            .failed_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(now);
        let due = self
            .failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .record(now);
        if let Some(count) = due {
            tracing::warn!(
                error = %error,
                failures = count,
                "permission checks: SpiceDB didn't answer; cached decisions serve up to their maximum age, the rest are denied"
            );
        }
    }

    /// A SpiceDB call answered: back to asking it past freshness.
    fn answered(&self) {
        *self
            .failed_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// SpiceDB failed recently and hasn't answered since.
    fn degraded(&self) -> bool {
        self.failed_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|at| at.elapsed() < DEGRADED_FOR)
    }

    /// `key` is being refreshed in the background, or its last refresh
    /// failed recently: asking SpiceDB for it again now would only wait.
    fn refresh_pending(&self, key: &Key) -> bool {
        self.refresh_failed.contains_key(key)
            || self
                .refreshing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(key)
    }

    /// `key`'s spread: 0–20 %, always the same for the same key, so
    /// decisions filled together don't expire together.
    fn spread(key: &Key) -> f64 {
        // A fixed-seed hasher: the same key always gets the same spread.
        let mut h = std::hash::DefaultHasher::new();
        key.principal.hash(&mut h);
        key.resource.hash(&mut h);
        (h.finish() % 1000) as f64 / 1000.0 * 0.2
    }

    /// `key`'s freshness: [`CacheConfig::fresh`] less its spread.
    fn fresh_for(&self, key: &Key) -> Duration {
        self.config.fresh.mul_f64(1.0 - Self::spread(key))
    }

    /// `key`'s safety net: [`CacheConfig::settled`] less its spread.
    fn settled_for(&self, key: &Key) -> Duration {
        self.config.settled.mul_f64(1.0 - Self::spread(key))
    }

    /// How `e` stands now. A decision is still right when Watch reaches a
    /// checkpoint after it was asked: any change since would have moved its
    /// epochs, and so its key (and an end moves them too, `Live`).
    fn standing(&self, e: &Entry) -> Standing {
        let known_right = self
            .live
            .caught_up_at()
            .filter(|at| *at > e.at)
            .unwrap_or(e.at);
        Standing {
            age: known_right.elapsed(),
            asked: e.at.elapsed(),
        }
    }

    /// Used without asking SpiceDB.
    fn is_fresh(&self, key: &Key, st: Standing) -> bool {
        st.age < self.fresh_for(key) && st.asked < self.settled_for(key)
    }

    /// Fresh, and late enough in it to be refreshed ahead of time.
    fn refresh_due(&self, key: &Key, st: Standing) -> bool {
        st.age >= self.fresh_for(key).mul_f64(0.75)
            || st.asked >= self.settled_for(key).mul_f64(0.75)
    }

    /// Asks SpiceDB again for `key` in the background, unless that is
    /// already happening; the cached answer serves meanwhile.
    fn refresh_later(&self, key: Key) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        {
            let mut refreshing = self
                .refreshing
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if !refreshing.insert(key) {
                return;
            }
        }
        let this = self.clone();
        runtime.spawn(async move {
            let aggregate = key.resource.aggregate();
            let asked = Instant::now();
            let answer = this
                .checker
                .permissions(key.principal, key.resource, this.live.token(aggregate))
                .await;
            match &answer {
                Ok(_) => {
                    this.answered();
                    this.refresh_failed.invalidate(&key);
                }
                Err(e) => {
                    this.failed(e);
                    this.refresh_failed.insert(key, ());
                }
            }
            // Kept only if nothing changed meanwhile: a revocation or any
            // other change moves the epoch, and the key with it.
            if let Ok(allowed) = answer
                && !this.live.revoked(aggregate, key.principal)
                && this.live.epochs(aggregate) == (key.everything, key.epoch)
            {
                this.cache.insert(key, Entry { allowed, at: asked });
            }
            this.refreshing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&key);
        });
    }

    /// Everything `principal` may do on `resource`. Never fails: when it
    /// can't know, it denies ([`Source::Unavailable`]).
    pub async fn decide(&self, principal: Uuid, resource: Resource) -> Decision {
        let decision = self.decide_inner(principal, resource).await;
        metrics::decision(decision.source.as_str());
        decision
    }

    async fn decide_inner(&self, principal: Uuid, resource: Resource) -> Decision {
        if !self.live.seeded() {
            // Not yet known what changes are on their way (the relay's first
            // run reads them): nothing is allowed.
            return Decision {
                allowed: 0,
                source: Source::Unavailable,
            };
        }
        let aggregate = resource.aggregate();
        let revoked = Decision {
            allowed: 0,
            source: Source::Revoked,
        };
        if self.live.revoked(aggregate, principal) {
            return revoked;
        }
        let (everything, epoch) = self.live.epochs(aggregate);
        let key = Key {
            principal,
            resource,
            everything,
            epoch,
        };
        let cached = self.cache.get(&key);
        let standing = cached.as_ref().map(|e| self.standing(e));
        if let Some(e) = cached
            && let Some(st) = standing
            && self.is_fresh(&key, st)
        {
            if self.refresh_due(&key, st) {
                self.refresh_later(key);
            }
            return Decision {
                allowed: e.allowed,
                source: Source::Cache,
            };
        }
        // SpiceDB is failing, or this decision's own refresh is under way
        // or just failed: a decision under the maximum age serves now (as it
        // would once a call failed), and one refresh tries again.
        if let Some(e) = cached
            && standing.is_some_and(|st| st.age < self.config.max_age)
            && (self.degraded() || self.refresh_pending(&key))
        {
            self.refresh_later(key);
            return Decision {
                allowed: e.allowed,
                source: Source::Stale,
            };
        }
        let asked = Instant::now();
        match self
            .checker
            .permissions(principal, resource, self.live.token(aggregate))
            .await
        {
            Ok(allowed) => {
                self.answered();
                self.refresh_failed.invalidate(&key);
                // A revocation may have committed while SpiceDB answered;
                // the epoch moved with it, so this goes under a key no
                // later check uses.
                if self.live.revoked(aggregate, principal) {
                    return revoked;
                }
                self.cache.insert(key, Entry { allowed, at: asked });
                Decision {
                    allowed,
                    source: Source::SpiceDb,
                }
            }
            Err(e) => {
                self.failed(&e);
                match cached {
                    Some(e) if self.standing(&e).age < self.config.max_age => Decision {
                        allowed: e.allowed,
                        source: Source::Stale,
                    },
                    _ => Decision {
                        allowed: 0,
                        source: Source::Unavailable,
                    },
                }
            }
        }
    }

    /// One question, through the same cache.
    pub async fn check(&self, principal: Uuid, question: Question) -> bool {
        let d = self.decide(principal, question.resource()).await;
        match question {
            Question::Workspace { capability, .. } => d.can(capability),
            Question::Channel { permission, .. } => d.allows(permission),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures_util::future::BoxFuture;

    use super::*;

    /// Allows everything and counts the questions.
    #[derive(Default)]
    struct Counting(AtomicUsize);

    impl Checker for Counting {
        fn permissions(
            &self,
            _principal: Uuid,
            _resource: Resource,
            _token: Option<String>,
        ) -> BoxFuture<'_, Result<u16, String>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(u16::MAX) })
        }
    }

    fn authorizer(fresh: Duration) -> (Authorizer, Arc<Counting>) {
        let checker = Arc::new(Counting::default());
        let live = Arc::new(Live::default());
        live.seed(&[]);
        let config = CacheConfig {
            fresh,
            ..CacheConfig::default()
        };
        (Authorizer::new(checker.clone(), live, config), checker)
    }

    fn key(principal: Uuid) -> Key {
        Key {
            principal,
            resource: Resource::Workspace(Uuid::nil()),
            everything: 0,
            epoch: 0,
        }
    }

    /// Allows everything, or fails after `delay` while `down`; counts.
    #[derive(Default)]
    struct Flaky {
        calls: AtomicUsize,
        down: std::sync::atomic::AtomicBool,
    }

    impl Checker for Flaky {
        fn permissions(
            &self,
            _principal: Uuid,
            _resource: Resource,
            _token: Option<String>,
        ) -> BoxFuture<'_, Result<u16, String>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let down = self.down.load(Ordering::SeqCst);
            Box::pin(async move {
                if down {
                    // As a slow SpiceDB timing out.
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    Err("timed out after 300 ms".to_owned())
                } else {
                    Ok(u16::MAX)
                }
            })
        }
    }

    #[tokio::test]
    async fn while_spicedb_fails_cached_decisions_serve_at_once_and_one_refresh_retries() {
        let checker = Arc::new(Flaky::default());
        let live = Arc::new(Live::default());
        live.seed(&[]);
        let config = CacheConfig {
            fresh: Duration::from_millis(100),
            ..CacheConfig::default()
        };
        let a = Authorizer::new(checker.clone(), live, config);
        let (who, ws) = (Uuid::now_v7(), Resource::Workspace(Uuid::now_v7()));
        let other = Resource::Workspace(Uuid::now_v7());
        assert_eq!(a.decide(who, ws).await.source, Source::SpiceDb);
        assert_eq!(a.decide(who, other).await.source, Source::SpiceDb);
        assert!(!a.degraded());

        // SpiceDB goes slow and failing; both decisions pass freshness.
        checker.down.store(true, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(120)).await;
        // The first to notice waits for the failure, then gets the cache.
        let first = Instant::now();
        assert_eq!(a.decide(who, ws).await.source, Source::Stale);
        assert!(first.elapsed() >= Duration::from_millis(300));
        assert!(a.degraded());
        // Now the other decision serves at once, with no call in the way,
        // however many ask; one background refresh tries SpiceDB again.
        let calls = checker.calls.load(Ordering::SeqCst);
        let at_once = Instant::now();
        let answers = futures_util::future::join_all((0..20).map(|_| a.decide(who, other))).await;
        assert!(at_once.elapsed() < Duration::from_millis(100), "no waiting");
        assert!(
            answers
                .iter()
                .all(|d| d.source == Source::Stale && d.allows(ChannelPermission::View))
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(
            checker.calls.load(Ordering::SeqCst),
            calls + 1,
            "one refresh"
        );

        // Back up: the background refresh answers, and freshness rules again.
        checker.down.store(false, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(350)).await;
        assert_eq!(
            a.decide(who, other).await.source,
            Source::Stale,
            "the failed refresh"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!a.degraded(), "an answer ends it");
        assert_eq!(
            a.decide(who, other).await.source,
            Source::Cache,
            "refreshed"
        );
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert_eq!(
            a.decide(who, other).await.source,
            Source::SpiceDb,
            "asked again past freshness"
        );
    }

    /// Answers after `delay_ms`; fails for the resources in `failing`.
    #[derive(Default)]
    struct Scripted {
        calls: AtomicUsize,
        delay_ms: std::sync::atomic::AtomicU64,
        failing: Mutex<HashSet<Resource>>,
    }

    impl Checker for Scripted {
        fn permissions(
            &self,
            _principal: Uuid,
            resource: Resource,
            _token: Option<String>,
        ) -> BoxFuture<'_, Result<u16, String>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let delay = Duration::from_millis(self.delay_ms.load(Ordering::SeqCst));
            let fails = self
                .failing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&resource);
            Box::pin(async move {
                tokio::time::sleep(delay).await;
                if fails {
                    Err(format!("timed out after {} ms", delay.as_millis()))
                } else {
                    Ok(u16::MAX)
                }
            })
        }
    }

    fn scripted() -> (Authorizer, Arc<Scripted>) {
        let checker = Arc::new(Scripted::default());
        let live = Arc::new(Live::default());
        live.seed(&[]);
        let config = CacheConfig {
            fresh: Duration::from_secs(1),
            ..CacheConfig::default()
        };
        (Authorizer::new(checker.clone(), live, config), checker)
    }

    #[tokio::test]
    async fn a_decision_whose_refresh_failed_serves_at_once_while_spicedb_answers_others() {
        let (a, checker) = scripted();
        let who = Uuid::now_v7();
        let mine = Resource::Workspace(Uuid::nil()); // = key(who)
        let fresh = a.fresh_for(&key(who));
        assert_eq!(a.decide(who, mine).await.source, Source::SpiceDb);

        // Used late in its freshness: refreshed ahead, and that refresh fails.
        tokio::time::sleep(fresh.mul_f64(0.8)).await;
        checker.delay_ms.store(300, Ordering::SeqCst);
        checker
            .failing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(mine);
        assert_eq!(a.decide(who, mine).await.source, Source::Cache);
        tokio::time::sleep(Duration::from_millis(350)).await;
        assert!(a.degraded());
        // Another decision is answered (as slowly): SpiceDB as a whole isn't
        // failing any more.
        let other = Resource::Workspace(Uuid::now_v7());
        assert_eq!(a.decide(who, other).await.source, Source::SpiceDb);
        assert!(!a.degraded(), "an answer ended the degraded state");

        // Past freshness, mine still serves at once (asking would wait out
        // the slow failure); one refresh retries.
        assert!(
            a.cache
                .get(&key(who))
                .is_some_and(|e| e.at.elapsed() >= fresh)
        );
        let calls = checker.calls.load(Ordering::SeqCst);
        let at_once = Instant::now();
        let d = a.decide(who, mine).await;
        assert!(at_once.elapsed() < Duration::from_millis(100), "no waiting");
        assert_eq!(d.source, Source::Stale);
        assert!(d.allows(ChannelPermission::View));
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(checker.calls.load(Ordering::SeqCst), calls + 1, "one retry");

        // Once it answers, freshness rules again.
        checker
            .failing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        tokio::time::sleep(Duration::from_millis(320)).await;
        assert_eq!(a.decide(who, mine).await.source, Source::Stale, "retrying");
        tokio::time::sleep(Duration::from_millis(320)).await;
        assert!(!a.refresh_pending(&key(who)));
        assert_eq!(a.decide(who, mine).await.source, Source::Cache, "refreshed");
    }

    #[tokio::test]
    async fn past_freshness_a_decision_being_refreshed_serves_without_a_second_call() {
        let (a, checker) = scripted();
        let who = Uuid::now_v7();
        let mine = Resource::Workspace(Uuid::nil()); // = key(who)
        let fresh = a.fresh_for(&key(who));
        assert_eq!(a.decide(who, mine).await.source, Source::SpiceDb);

        // Refreshed ahead by a slow SpiceDB that is still answering when
        // the decision passes its freshness.
        tokio::time::sleep(fresh.mul_f64(0.8)).await;
        checker.delay_ms.store(400, Ordering::SeqCst);
        assert_eq!(a.decide(who, mine).await.source, Source::Cache);
        tokio::time::sleep(fresh.mul_f64(0.2) + Duration::from_millis(20)).await;
        let calls = checker.calls.load(Ordering::SeqCst);
        let at_once = Instant::now();
        assert_eq!(a.decide(who, mine).await.source, Source::Stale);
        assert!(at_once.elapsed() < Duration::from_millis(100), "no waiting");
        assert_eq!(
            checker.calls.load(Ordering::SeqCst),
            calls,
            "no second call"
        );
        assert!(!a.degraded());

        tokio::time::sleep(Duration::from_millis(450)).await;
        assert_eq!(a.decide(who, mine).await.source, Source::Cache, "refreshed");
    }

    fn with(config: CacheConfig) -> (Authorizer, Arc<Counting>) {
        let checker = Arc::new(Counting::default());
        let live = Arc::new(Live::default());
        live.seed(&[]);
        (Authorizer::new(checker.clone(), live, config), checker)
    }

    #[tokio::test]
    async fn while_watch_keeps_up_a_decision_lasts_until_the_safety_net() {
        let (a, checker) = with(CacheConfig {
            fresh: Duration::from_millis(100),
            settled: Duration::from_millis(600),
            ..CacheConfig::default()
        });
        let (who, ws) = (Uuid::now_v7(), Resource::Workspace(Uuid::now_v7()));
        assert_eq!(a.decide(who, ws).await.source, Source::SpiceDb);
        // Watch reaches a checkpoint every 50 ms; three times the freshness
        // later the decision is still used without asking.
        for _ in 0..6 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            a.live.caught_up();
            assert_eq!(a.decide(who, ws).await.source, Source::Cache);
        }
        assert_eq!(checker.0.load(Ordering::SeqCst), 1, "not asked again");
        // Near the safety net it's asked again ahead of time, never in the way.
        for _ in 0..8 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            a.live.caught_up();
            assert_eq!(a.decide(who, ws).await.source, Source::Cache);
        }
        assert!(
            checker.0.load(Ordering::SeqCst) >= 2,
            "refreshed by the safety net"
        );
    }

    #[tokio::test]
    async fn once_watch_goes_quiet_freshness_counts_from_its_last_checkpoint() {
        let (a, checker) = with(CacheConfig {
            fresh: Duration::from_millis(200),
            ..CacheConfig::default()
        });
        let (who, ws) = (Uuid::now_v7(), Resource::Workspace(Uuid::now_v7()));
        assert_eq!(a.decide(who, ws).await.source, Source::SpiceDb);
        tokio::time::sleep(Duration::from_millis(150)).await;
        a.live.caught_up(); // the last word from Watch
        tokio::time::sleep(Duration::from_millis(80)).await;
        // Past freshness since asked, not since Watch's last checkpoint.
        assert_eq!(a.decide(who, ws).await.source, Source::Cache);
        tokio::time::sleep(Duration::from_millis(220)).await;
        assert_eq!(
            a.decide(who, ws).await.source,
            Source::SpiceDb,
            "asked again"
        );
        assert_eq!(checker.0.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_checkpoint_from_before_a_decision_doesn_t_extend_it() {
        let (a, _) = with(CacheConfig {
            fresh: Duration::from_millis(100),
            ..CacheConfig::default()
        });
        a.live.caught_up();
        let (who, ws) = (Uuid::now_v7(), Resource::Workspace(Uuid::now_v7()));
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert_eq!(a.decide(who, ws).await.source, Source::SpiceDb);
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert_eq!(a.decide(who, ws).await.source, Source::SpiceDb);
    }

    #[tokio::test]
    async fn an_end_drops_the_decisions_of_its_workspace_only() {
        let (a, checker) = with(CacheConfig::default());
        let (who, ws, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let (ws, other) = (Resource::Workspace(ws), Resource::Workspace(other));
        for r in [ws, other] {
            assert_eq!(a.decide(who, r).await.source, Source::SpiceDb);
            assert_eq!(a.decide(who, r).await.source, Source::Cache);
        }
        // A relationship in `ws` ended just over END_MARGIN ago.
        let margin = i64::try_from(crate::live::END_MARGIN.as_millis()).unwrap();
        a.live
            .ends_at(Some(ws.aggregate()), crate::live::now_ms() - margin - 10);
        assert_eq!(
            a.decide(who, ws).await.source,
            Source::SpiceDb,
            "asked again"
        );
        assert_eq!(
            a.decide(who, other).await.source,
            Source::Cache,
            "untouched"
        );
        assert_eq!(checker.0.load(Ordering::SeqCst), 3);
        // One that can't be placed ends: everything is asked again.
        a.live.ends_at(None, crate::live::now_ms() - margin - 10);
        assert_eq!(a.decide(who, other).await.source, Source::SpiceDb);
    }

    #[tokio::test]
    async fn without_a_cached_decision_a_failing_spicedb_denies() {
        let checker = Arc::new(Flaky::default());
        checker.down.store(true, Ordering::SeqCst);
        let live = Arc::new(Live::default());
        live.seed(&[]);
        let a = Authorizer::new(checker, live, CacheConfig::default());
        let d = a
            .decide(Uuid::now_v7(), Resource::Workspace(Uuid::now_v7()))
            .await;
        assert_eq!(d.source, Source::Unavailable);
        assert!(!d.allows(ChannelPermission::View));
        // Degraded doesn't invent decisions: still denied, still asked.
        let d = a
            .decide(Uuid::now_v7(), Resource::Workspace(Uuid::now_v7()))
            .await;
        assert_eq!(d.source, Source::Unavailable);
    }

    #[test]
    fn failures_are_logged_once_per_interval_with_a_count() {
        let mut log = FailureLog::default();
        let t0 = Instant::now();
        assert_eq!(log.record(t0), Some(1), "the first at once");
        for i in 1..=5 {
            assert_eq!(log.record(t0 + Duration::from_secs(i)), None);
        }
        assert_eq!(log.record(t0 + LOG_EVERY), Some(6), "then the count since");
        assert_eq!(log.record(t0 + LOG_EVERY + Duration::from_secs(1)), None);
    }

    #[test]
    fn freshness_is_spread_by_key_within_a_fifth() {
        let (a, _) = authorizer(Duration::from_secs(30));
        let spreads: HashSet<Duration> = (0..200)
            .map(|_| {
                let k = key(Uuid::now_v7());
                let f = a.fresh_for(&k);
                assert_eq!(f, a.fresh_for(&k), "the same key, the same freshness");
                assert!(f <= Duration::from_secs(30) && f >= Duration::from_secs(24));
                f
            })
            .collect();
        assert!(spreads.len() > 50, "decisions filled together expire apart");
    }

    #[tokio::test]
    async fn a_busy_decision_is_refreshed_ahead_once_while_the_cache_serves() {
        let (a, checker) = authorizer(Duration::from_millis(400));
        let (who, ws) = (Uuid::now_v7(), Resource::Workspace(Uuid::now_v7()));
        assert_eq!(a.decide(who, ws).await.source, Source::SpiceDb);
        // Past three quarters of the longest freshness (300 ms), inside the
        // shortest (320 ms): due for a refresh, still fresh.
        tokio::time::sleep(Duration::from_millis(305)).await;
        let answers = futures_util::future::join_all((0..10).map(|_| a.decide(who, ws))).await;
        assert!(answers.iter().all(|d| d.source == Source::Cache));
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(
            checker.0.load(Ordering::SeqCst),
            2,
            "one background refresh, however many asked"
        );
        // The refreshed decision is fresh again past the first one's end.
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(a.decide(who, ws).await.source, Source::Cache);
        assert_eq!(checker.0.load(Ordering::SeqCst), 2);
    }
}
