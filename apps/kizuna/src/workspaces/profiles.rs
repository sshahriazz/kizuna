//! Profiles by id (slice 6.1, `identity.fetch_profiles`): who wrote a
//! message. Directory says who shares a workspace with the asker; identity
//! has their names. Anyone else is left out, the same as an unknown id, so
//! an id can't be probed.

use kizuna_contract_identity::profiles as contract;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

impl Workspaces {
    /// The profiles of `asked` that `principal` may see (co-members and
    /// themselves), in the order asked, each once.
    ///
    /// # Errors
    /// `Invalid` past `PROFILES_MAX` or for an id that isn't one;
    /// `Unavailable` when a module fails.
    pub async fn fetch_profiles(
        &self,
        principal: Uuid,
        asked: &[Vec<u8>],
    ) -> Result<contract::Profiles, Error> {
        if asked.len() > contract::PROFILES_MAX {
            return Err(Error::Invalid(contract::TOO_MANY_PROFILES.into()));
        }
        let mut ids = Vec::with_capacity(asked.len());
        for raw in asked {
            let id = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let visible = self
            .directory
            .co_members(principal, &ids)
            .await
            .map_err(unavailable)?;
        let mut found = self
            .identity
            .store()
            .profiles(&visible)
            .await
            .map_err(unavailable)?;
        let at = |p: &contract::Profile| {
            ids.iter()
                .position(|id| id.as_bytes()[..] == p.principal_id[..])
                .unwrap_or(usize::MAX)
        };
        found.sort_by_key(at);
        Ok(contract::Profiles { profiles: found })
    }
}
