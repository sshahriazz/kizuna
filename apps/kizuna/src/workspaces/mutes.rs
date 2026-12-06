//! Mute (slice 8.3; docs/03 §5.6): per channel, per workspace or
//! everywhere, until a time or until unmuted. A muted conversation never
//! counts as unread (the app applies it: `channel_muted`). Levels, DND and
//! the digest join these preferences with 13.3 and 13.4.
//!
//! Muting a workspace needs membership; a channel, that the person can see
//! it (decision cache). Anything else is refused the same way, so ids
//! can't be probed.

use kizuna_contract_readstate as contract;
use kizuna_module_readstate::{Muted, Pref, Scope};
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

/// Refused: a workspace or channel the person isn't in or can't see.
pub const CANT_MUTE: &str = "You can't mute that.";

fn to_contract(p: &Pref) -> contract::NotificationPref {
    let (kind, id) = match p.scope {
        Scope::Global => (contract::ScopeKind::Global, Vec::new()),
        Scope::Workspace(id) => (contract::ScopeKind::Workspace, id.as_bytes().to_vec()),
        Scope::Channel(id) => (contract::ScopeKind::Channel, id.as_bytes().to_vec()),
    };
    let (muted, until) = match p.muted {
        Muted::No => (false, 0),
        Muted::Until(ms) => (true, ms),
        Muted::Forever => (true, 0),
    };
    contract::NotificationPref {
        scope_kind: kind.into(),
        scope_id: id,
        muted,
        muted_until_ms: until,
    }
}

impl Workspaces {
    /// What one asked preference applies to, if `principal` may set it.
    async fn scope(&self, principal: Uuid, p: &contract::NotificationPref) -> Result<Scope, Error> {
        let id = || Uuid::from_slice(&p.scope_id).map_err(|_| Error::Invalid(MALFORMED.into()));
        match p.scope_kind() {
            contract::ScopeKind::Global => Ok(Scope::Global),
            contract::ScopeKind::Workspace => {
                let ws = id()?;
                self.directory
                    .membership(ws, principal)
                    .await
                    .map_err(unavailable)?
                    .ok_or(Error::Forbidden(CANT_MUTE))?;
                Ok(Scope::Workspace(ws))
            }
            contract::ScopeKind::Channel => {
                let channel = id()?;
                if self.can_see(principal, &[channel]).await? == [true] {
                    Ok(Scope::Channel(channel))
                } else {
                    Err(Error::Forbidden(CANT_MUTE))
                }
            }
            contract::ScopeKind::Unspecified => Err(Error::Invalid(MALFORMED.into())),
        }
    }

    /// Mutes or unmutes each asked scope; all are checked before any is
    /// written. Returns what was set.
    ///
    /// # Errors
    /// `Invalid` for too many or a malformed one; `Forbidden`
    /// (`CANT_MUTE`); `Unavailable` when a module fails.
    pub async fn set_notification_prefs(
        &self,
        principal: Uuid,
        asked: &contract::SetNotificationPrefs,
    ) -> Result<contract::NotificationPrefs, Error> {
        if asked.prefs.len() > contract::PREFS_MAX {
            return Err(Error::Invalid(contract::TOO_MANY_PREFS.into()));
        }
        let mut wanted = Vec::with_capacity(asked.prefs.len());
        for p in &asked.prefs {
            let muted = match (p.muted, p.muted_until_ms) {
                (false, _) => Muted::No,
                (true, 0) => Muted::Forever,
                (true, ms) => Muted::Until(ms),
            };
            wanted.push((self.scope(principal, p).await?, muted));
        }
        let mut set = Vec::with_capacity(wanted.len());
        for (scope, muted) in wanted {
            set.push(
                self.readstate
                    .set_muted(principal, scope, muted)
                    .await
                    .map_err(unavailable)?,
            );
        }
        Ok(contract::NotificationPrefs {
            prefs: set.iter().map(to_contract).collect(),
        })
    }

    /// `principal`'s mutes in force now.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn fetch_notification_prefs(
        &self,
        principal: Uuid,
    ) -> Result<contract::NotificationPrefs, Error> {
        Ok(contract::NotificationPrefs {
            prefs: self
                .readstate
                .mutes(principal)
                .await
                .map_err(unavailable)?
                .iter()
                .map(to_contract)
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_go_on_the_wire_as_set() {
        let ch = Uuid::now_v7();
        let p = to_contract(&Pref {
            scope: Scope::Channel(ch),
            muted: Muted::Forever,
        });
        assert_eq!(p.scope_kind(), contract::ScopeKind::Channel);
        assert_eq!((p.muted, p.muted_until_ms), (true, 0));
        let p = to_contract(&Pref {
            scope: Scope::Global,
            muted: Muted::Until(5),
        });
        assert!(p.scope_id.is_empty() && p.muted && p.muted_until_ms == 5);
        assert!(
            !to_contract(&Pref {
                scope: Scope::Global,
                muted: Muted::No
            })
            .muted
        );
    }
}
