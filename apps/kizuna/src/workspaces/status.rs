//! Custom status (slice 8.4, `identity.set_status`): an emoji and a line
//! of text on your profile, cleared at a time you pick. The text is
//! Restricted content (docs/03 §5.2): sealed with your own data key, as a
//! draft is ([`super::drafts`]); the emoji is kept plain. The status rides
//! on `Profile.status`, so whoever may see your profile sees it, and the
//! caller tells those watching you, as for a profile change.
//!
//! A status that cleared itself is left out when read (identity compares
//! with the database's clock), so nothing runs when one expires; the apps
//! drop it at `expires_at_ms` themselves.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use kizuna_contract_identity::profiles::Profile;
use kizuna_contract_identity::status::{self as contract, CustomStatus};
use kizuna_module_crypto::{DataKey, Owner};
use kizuna_module_identity::Store;
use kizuna_module_identity::store::status::{
    ProfileRow, SealedStatus, SealedText, StatusPut, status_aad,
};
use uuid::Uuid;

use super::{Error, Workspaces, unavailable};

/// The status can't be sealed now (no keys, or the key service is down).
pub const STATUS_CANT_SAVE: &str = "Your status can't be saved right now. Try again shortly.";
/// The person is gone.
const GONE: &str = "Your account isn't here any more.";

/// Now, in milliseconds since the epoch.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// `s` with its text opened by `keys`; a text that doesn't open is left
/// out (the emoji stays), and so is a status with nothing left.
fn opened(principal: Uuid, s: SealedStatus, keys: &HashMap<Uuid, DataKey>) -> Option<CustomStatus> {
    let text = s.text.and_then(|t| {
        let aad = status_aad(principal, t.key_id);
        let plain = keys
            .get(&t.key_id)
            .and_then(|k| k.open(&t.ciphertext, &t.nonce, &aad).ok())
            .and_then(|b| String::from_utf8(b).ok());
        if plain.is_none() {
            tracing::warn!(%principal, "a status text didn't open: left out");
        }
        plain
    });
    let text = text.unwrap_or_default();
    (!s.emoji.is_empty() || !text.is_empty()).then_some(CustomStatus {
        emoji: s.emoji,
        text,
        expires_at_ms: s.expires_at_ms,
    })
}

impl Workspaces {
    /// `rows`' profiles with their statuses opened, in the same order. The
    /// keys are loaded once for them all; when they can't be, the texts
    /// are left out (a profile still shows).
    pub(super) async fn with_statuses(&self, rows: Vec<ProfileRow>) -> Vec<Profile> {
        let mut ids: Vec<Uuid> = rows
            .iter()
            .filter_map(|r| r.status.as_ref()?.text.as_ref().map(|t| t.key_id))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let keys = match (&self.keys, ids.is_empty()) {
            (Some(vault), false) => vault.load(&ids).await.unwrap_or_else(|err| {
                tracing::warn!(%err, "status keys didn't load: texts left out");
                HashMap::new()
            }),
            _ => HashMap::new(),
        };
        rows.into_iter()
            .map(|r| {
                let mut profile = r.profile;
                let principal = Uuid::from_slice(&profile.principal_id).unwrap_or_default();
                profile.status = r.status.and_then(|s| opened(principal, s, &keys));
                profile
            })
            .collect()
    }

    /// Replaces `principal`'s status as `asked` says (empty clears it):
    /// their profile as it is now.
    ///
    /// # Errors
    /// `Invalid` for a status that breaks its rules (what to show);
    /// `NotFound` when the person is gone; `Down` when the text can't be
    /// sealed now; `Unavailable` when the database fails.
    pub async fn set_status(
        &self,
        principal: Uuid,
        asked: &contract::SetStatus,
    ) -> Result<Profile, Error> {
        let change =
            contract::checked(asked, now_ms()).map_err(|why| Error::Invalid(why.into()))?;
        let text = change.as_ref().map(|c| c.text.as_str()).unwrap_or_default();
        // Before the transaction: OpenBao is never waited on with a
        // connection held.
        let key = if text.is_empty() {
            None
        } else {
            let vault = self
                .keys
                .as_ref()
                .ok_or_else(|| Error::Down(STATUS_CANT_SAVE, "no [openbao] transit_key".into()))?;
            let prepared = vault
                .prepare(Owner::Personal(principal))
                .await
                .map_err(key_error)?;
            Some((vault, prepared))
        };
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let sealed = match key {
            Some((vault, prepared)) => {
                let key = vault.settle(&mut tx, prepared).await.map_err(key_error)?;
                let s = key
                    .seal(text.as_bytes(), &status_aad(principal, key.id()))
                    .map_err(unavailable)?;
                Some(SealedText {
                    key_id: key.id(),
                    ciphertext: s.ciphertext,
                    nonce: s.nonce.to_vec(),
                })
            }
            None => None,
        };
        let put = StatusPut {
            emoji: change.as_ref().map(|c| c.emoji.as_str()),
            text: sealed.as_ref(),
            expires_at_ms: change.as_ref().and_then(|c| c.expires_at_ms),
        };
        let row = Store::set_status_in(&mut tx, principal, &put)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(GONE.into()))?;
        tx.commit().await.map_err(unavailable)?;
        let mut profile = row.profile;
        profile.status = change.map(|c| CustomStatus {
            emoji: c.emoji,
            text: c.text,
            expires_at_ms: c.expires_at_ms.unwrap_or(0),
        });
        Ok(profile)
    }
}

/// A data-key failure as the person setting a status sees it.
fn key_error(e: kizuna_module_crypto::Error) -> Error {
    match e {
        kizuna_module_crypto::Error::Kek(why) => Error::Down(STATUS_CANT_SAVE, why),
        other => unavailable(other),
    }
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
