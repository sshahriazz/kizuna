//! The channels a person can view, for message search's filter (slice
//! 12.2; docs/03 §5.8): SpiceDB's `LookupResources(channel, view, user)`,
//! cached per person.
//!
//! - **Kept** for [`VIEWABLE_FOR`] at most, and dropped sooner when Watch
//!   says anything may have changed (a role's or a channel's
//!   relationships, a gap): the cache's "everything" epoch. A list is read
//!   at least as fresh as the newest revision Watch reported, so one read
//!   just after the epoch moved isn't from before the change that moved
//!   it (SpiceDB's quantized revisions could be, up to 5 s older).
//! - **Dropped for one person** when the app says their channels changed
//!   ([`Access::viewable_changed`]: they made or joined a channel, or were
//!   given one; follow-up of 12.2). Their next read waits briefly for the
//!   relay to write that change, then reads at least as fresh as it, so a
//!   list read before SpiceDB had the channel is never kept.
//! - **A filter, not the decision:** a channel added since shows up within
//!   that time; one taken away may still be listed for it, so whoever
//!   uses the list checks each result again through the decision cache,
//!   which denies a revocation at once.
//! - **Fail closed:** SpiceDB failing is an error, never an empty or old
//!   list.

use std::sync::Arc;
use std::time::Duration;

use kizuna_contract_authz::ChannelPermission;
use moka::ops::compute::Op;
use moka::sync::Cache;
use uuid::Uuid;

use crate::{Access, Error};

/// How long one person's list is kept.
pub const VIEWABLE_FOR: Duration = Duration::from_secs(30);
/// People whose lists are kept.
const VIEWABLE_PEOPLE: u64 = 10_000;
/// How long a read after a change waits for the relay to write it.
const RELAY_WAIT: Duration = Duration::from_secs(2);

/// Each person's viewable channels, with the epoch they were read at; and
/// those whose channels just changed, with the aggregate the change was
/// written in (their next read is at least as fresh as it).
#[derive(Clone)]
pub(crate) struct Viewable {
    lists: Cache<Uuid, (u64, Arc<[Uuid]>)>,
    changed: Cache<Uuid, Uuid>,
}

impl Default for Viewable {
    fn default() -> Self {
        fn cache<V: Clone + Send + Sync + 'static>() -> Cache<Uuid, V> {
            Cache::builder()
                .max_capacity(VIEWABLE_PEOPLE)
                .time_to_live(VIEWABLE_FOR)
                .build()
        }
        Self {
            lists: cache(),
            changed: cache(),
        }
    }
}

impl Access {
    /// The channels (DMs and threads included) `principal` can view, as
    /// SpiceDB lists them (cached; see the module).
    ///
    /// # Errors
    /// `Unavailable` when SpiceDB fails.
    pub async fn viewable_channels(&self, principal: Uuid) -> Result<Arc<[Uuid]>, Error> {
        let epoch = self.live.epochs(Uuid::nil()).0;
        let changed = self.viewable.changed.get(&principal);
        if changed.is_none()
            && let Some((at, list)) = self.viewable.lists.get(&principal)
            && at == epoch
        {
            return Ok(list);
        }
        // After a change: once the relay has written it, read at least as
        // fresh as it; until then, read but don't keep. Otherwise at least
        // as fresh as the newest revision Watch reported, so a list read
        // after the epoch moved has what moved it.
        let (token, keep) = match changed {
            Some(aggregate) => {
                let settled = self.settled(aggregate, RELAY_WAIT).await;
                (self.live.token(aggregate), settled)
            }
            None => (self.live.token(Uuid::nil()), true),
        };
        let list: Arc<[Uuid]> = self
            .spicedb
            .channels(principal, ChannelPermission::View, token)
            .await
            .map_err(Error::Unavailable)?
            .into();
        if keep {
            self.viewable.lists.insert(principal, (epoch, list.clone()));
            if let Some(aggregate) = changed {
                // Unless another change came meanwhile.
                self.viewable
                    .changed
                    .entry(principal)
                    .and_compute_with(|now| match now {
                        Some(e) if *e.value() == aggregate => Op::Remove,
                        _ => Op::Nop,
                    });
            }
        }
        Ok(list)
    }

    /// `principal`'s channels changed through `aggregate` (the workspace
    /// whose outbox has the change, or that the change is in): their list
    /// is dropped now, and the next one is read at least as fresh as that
    /// change once the relay has written it.
    pub fn viewable_changed(&self, principal: Uuid, aggregate: Uuid) {
        self.viewable.changed.insert(principal, aggregate);
        self.viewable.lists.invalidate(&principal);
    }
}
