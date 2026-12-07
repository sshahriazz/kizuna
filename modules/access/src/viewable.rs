//! The channels a person can view, for message search's filter (slice
//! 12.2; docs/03 §5.8): SpiceDB's `LookupResources(channel, view, user)`,
//! cached per person.
//!
//! - **Kept** for [`VIEWABLE_FOR`] at most, and dropped sooner when Watch
//!   says anything may have changed (a role's or a channel's
//!   relationships, a gap): the cache's "everything" epoch.
//! - **A filter, not the decision:** a channel added since shows up within
//!   that time; one taken away may still be listed for it, so whoever
//!   uses the list checks each result again through the decision cache,
//!   which denies a revocation at once.
//! - **Fail closed:** SpiceDB failing is an error, never an empty or old
//!   list.

use std::sync::Arc;
use std::time::Duration;

use kizuna_contract_authz::ChannelPermission;
use moka::sync::Cache;
use uuid::Uuid;

use crate::{Access, Error};

/// How long one person's list is kept.
pub const VIEWABLE_FOR: Duration = Duration::from_secs(30);
/// People whose lists are kept.
const VIEWABLE_PEOPLE: u64 = 10_000;

/// Each person's viewable channels, with the epoch they were read at.
#[derive(Clone)]
pub(crate) struct Viewable(Cache<Uuid, (u64, Arc<[Uuid]>)>);

impl Default for Viewable {
    fn default() -> Self {
        Self(
            Cache::builder()
                .max_capacity(VIEWABLE_PEOPLE)
                .time_to_live(VIEWABLE_FOR)
                .build(),
        )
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
        if let Some((at, list)) = self.viewable.0.get(&principal)
            && at == epoch
        {
            return Ok(list);
        }
        let list: Arc<[Uuid]> = self
            .spicedb
            .channels(principal, ChannelPermission::View)
            .await
            .map_err(Error::Unavailable)?
            .into();
        self.viewable.0.insert(principal, (epoch, list.clone()));
        Ok(list)
    }
}
