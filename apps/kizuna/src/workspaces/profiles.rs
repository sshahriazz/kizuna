//! Profiles by id (slice 6.1, `identity.fetch_profiles`): who wrote a
//! message. Directory says who shares a workspace with the asker; identity
//! has their names. Anyone else is left out, the same as an unknown id, so
//! an id can't be probed. And your own profile changed (slice 3.4,
//! `identity.update_profile`): checked by the contract's rules, kept in
//! one statement; the caller tells those who see it. Each profile comes
//! with its custom status ([`super::status`], slice 8.4).

use std::collections::HashSet;

use kizuna_contract_identity::profiles as contract;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

/// `asked` as ids, each once in the order asked, at most `max.0` (else
/// `Invalid(max.1)`).
pub(super) fn distinct(asked: &[Vec<u8>], max: (usize, &str)) -> Result<Vec<Uuid>, Error> {
    if asked.len() > max.0 {
        return Err(Error::Invalid(max.1.into()));
    }
    let mut seen = HashSet::with_capacity(asked.len());
    let mut ids = Vec::with_capacity(asked.len());
    for raw in asked {
        let id = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        if seen.insert(id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

impl Workspaces {
    /// Which of `asked` `principal` may see (co-members and themselves;
    /// presence, slice 8.1), each once, at most `max.0`.
    ///
    /// # Errors
    /// `Invalid` past the limit (`max.1`) or for an id that isn't one;
    /// `Unavailable` when directory fails.
    pub async fn people_seen(
        &self,
        principal: Uuid,
        asked: &[Vec<u8>],
        max: (usize, &str),
    ) -> Result<Vec<Uuid>, Error> {
        let ids = distinct(asked, max)?;
        self.directory
            .co_members(principal, &ids)
            .await
            .map_err(unavailable)
    }

    /// Those of `people` who share a workspace with `principal`.
    ///
    /// # Errors
    /// `Unavailable` when the directory fails.
    pub async fn co_members(&self, principal: Uuid, people: &[Uuid]) -> Result<Vec<Uuid>, Error> {
        self.directory
            .co_members(principal, people)
            .await
            .map_err(unavailable)
    }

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
        let ids = distinct(asked, (contract::PROFILES_MAX, contract::TOO_MANY_PROFILES))?;
        let visible = self
            .directory
            .co_members(principal, &ids)
            .await
            .map_err(unavailable)?;
        let rows = self
            .identity
            .store()
            .profile_rows(&visible)
            .await
            .map_err(unavailable)?;
        let mut found = self.with_statuses(rows).await;
        let at = |p: &contract::Profile| {
            ids.iter()
                .position(|id| id.as_bytes()[..] == p.principal_id[..])
                .unwrap_or(usize::MAX)
        };
        found.sort_by_key(at);
        Ok(contract::Profiles { profiles: found })
    }

    /// Changes `principal`'s own profile as `asked` says: the profile as
    /// it is now.
    ///
    /// # Errors
    /// `Invalid` for a field that breaks its rule (what to show), or
    /// nothing to change; `NotFound` when the person is gone; `Unavailable`
    /// when identity fails.
    pub async fn update_profile(
        &self,
        principal: Uuid,
        asked: &contract::UpdateProfile,
    ) -> Result<contract::Profile, Error> {
        let change = contract::checked(asked).map_err(|why| Error::Invalid(why.into()))?;
        let gone = || Error::NotFound("Your account isn't here any more.".into());
        // The row first (locked), then the picture (11.5): one transaction.
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let (row, before) =
            kizuna_module_identity::Store::update_profile_in(&mut tx, principal, &change)
                .await
                .map_err(unavailable)?
                .ok_or_else(gone)?;
        if let Some(next) = change.avatar {
            let next = next.map(Uuid::from_bytes);
            let swapped = Self::swap_picture_in(
                &mut tx,
                (principal, kizuna_module_media::Picture::Avatar, None),
                before,
                next,
            )
            .await?;
            if !swapped {
                return Err(Error::Invalid(contract::BAD_AVATAR.into()));
            }
        }
        tx.commit().await.map_err(unavailable)?;
        let mut now = self.with_statuses(vec![row]).await;
        Ok(now.pop().unwrap_or_default())
    }
}

#[cfg(test)]
#[path = "profiles_tests.rs"]
mod tests;
