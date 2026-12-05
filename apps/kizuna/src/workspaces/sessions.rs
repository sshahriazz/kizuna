//! Signing out sessions with an idempotency key (slice 6.3): the identity
//! module revokes in the command's transaction, after the key
//! ([`super::once`]); a retry answers how many the first one signed out,
//! not 0. Here because the workspace service is the app's join of modules
//! with the pool.

use kizuna_contract_identity::sessions;
use kizuna_module_identity::{RevokeTarget, Store};
use uuid::Uuid;

use super::once::{self, Done, Key};
use super::{Error, Workspaces, unavailable};

impl Workspaces {
    /// Signs out `principal`'s `target` sessions (`current` asks); how many
    /// were still active. Their connections are closed once it commits.
    ///
    /// # Errors
    /// `Invalid` for a key used for another command; `Unavailable` when the
    /// database fails.
    pub async fn revoke_sessions_once(
        &self,
        principal: Uuid,
        current: Uuid,
        target: RevokeTarget,
        key: Option<Key>,
    ) -> Result<Done<sessions::SessionsRevoked>, Error> {
        const COMMAND: &str = sessions::REVOKE_SESSION;
        if let Some(answer) = self.replay(principal, key, COMMAND).await? {
            return Ok(Done::again(answer));
        }
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        if let Some(answer) = once::claimed(&mut tx, principal, key, COMMAND).await? {
            return Ok(Done::again(answer));
        }
        let ids = Store::revoke_in(&mut tx, principal, current, target)
            .await
            .map_err(unavailable)?;
        let answer = sessions::SessionsRevoked {
            revoked: u32::try_from(ids.len()).unwrap_or(u32::MAX),
        };
        once::recorded(&mut tx, principal, key, COMMAND, &answer).await?;
        tx.commit().await.map_err(unavailable)?;
        self.identity.revoked(principal, ids);
        Ok(Done::new(answer))
    }
}
