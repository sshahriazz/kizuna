//! Permission decisions (docs/02 §12.6, ADR 028): one SpiceDB call answers
//! everything a person may do on one workspace or channel, cached per
//! (principal, workspace or channel), so sending, typing and reading never
//! call SpiceDB.
//!
//! - A revocation committed here but not yet in SpiceDB denies at once
//!   ([`crate::live`]).
//! - A cached decision is used while fresh; after that SpiceDB is asked
//!   again (at least as fresh as the last change applied there).
//! - **Fail closed:** if SpiceDB can't answer, a cached decision younger
//!   than the maximum age still serves; anything else is denied.
//! - Any change in the workspace (a commit here, the relay applying it, a
//!   Watch event, the reconcile) moves its epoch, part of the cache key, so
//!   no decision from before a change is used after it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use kizuna_contract_authz::{Capability, ChannelPermission};
use moka::sync::Cache;
use uuid::Uuid;

use crate::live::Live;
use crate::spicedb::Checker;
use crate::{Question, Resource, metrics};

/// How long decisions are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheConfig {
    /// Used without asking SpiceDB for this long. It also bounds how long a
    /// share or role with an end outlives it here (SpiceDB ends it on time).
    pub fresh: Duration,
    /// Served while SpiceDB can't answer, up to this age; then denied.
    pub max_age: Duration,
    /// Decisions kept (least recently used go first).
    pub capacity: u64,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            fresh: Duration::from_secs(30),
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
    at: Instant,
}

/// Answers permission questions; cheap to clone.
#[derive(Clone)]
pub struct Authorizer {
    checker: Arc<dyn Checker>,
    live: Arc<Live>,
    cache: Cache<Key, Entry>,
    config: CacheConfig,
}

impl Authorizer {
    pub(crate) fn new(checker: Arc<dyn Checker>, live: Arc<Live>, config: CacheConfig) -> Self {
        Self {
            checker,
            live,
            cache: Cache::builder()
                .max_capacity(config.capacity)
                .time_to_live(config.max_age)
                .build(),
            config,
        }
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
        if let Some(e) = cached
            && e.at.elapsed() < self.config.fresh
        {
            return Decision {
                allowed: e.allowed,
                source: Source::Cache,
            };
        }
        let asked = Instant::now();
        match self
            .checker
            .permissions(principal, resource, self.live.token(aggregate))
            .await
        {
            Ok(allowed) => {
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
                tracing::warn!(error = %e, "permission check: SpiceDB didn't answer");
                match cached {
                    Some(e) if e.at.elapsed() < self.config.max_age => Decision {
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
