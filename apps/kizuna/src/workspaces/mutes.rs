//! Mute (slice 8.3; docs/03 §5.6): per channel, per workspace or
//! everywhere, until a time or until unmuted. A muted conversation never
//! counts as unread (the app applies it: `channel_muted`). Levels and the
//! do not disturb schedule (13.3, [`super::notify_levels`]) are set and
//! fetched with them; the digest joins with 13.4.
//!
//! Setting anything for a workspace needs membership; for a channel, that
//! the person can see it (decision cache). Anything else is refused the
//! same way, so ids can't be probed.

use kizuna_contract_readstate as contract;
use kizuna_module_readstate::{Muted, Pref, Scope};
use uuid::Uuid;

use super::notify_levels::{
    level_of, level_to_contract, schedule_of, schedule_to_contract, scope_to_contract,
};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// Refused: a workspace or channel the person isn't in or can't see.
pub const CANT_MUTE: &str = "You can't mute that.";

fn to_contract(p: &Pref) -> contract::NotificationPref {
    let (kind, id) = scope_to_contract(p.scope);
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
    async fn scope(&self, principal: Uuid, kind: i32, scope_id: &[u8]) -> Result<Scope, Error> {
        let id = || Uuid::from_slice(scope_id).map_err(|_| Error::Invalid(MALFORMED.into()));
        let kind = contract::ScopeKind::try_from(kind).unwrap_or(contract::ScopeKind::Unspecified);
        match kind {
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

    /// Mutes or unmutes each asked scope, sets each asked level, and keeps
    /// the schedule if one is asked; all are checked before any is written
    /// (the schedule's time zone, against the database's, first). Returns
    /// what was set.
    ///
    /// # Errors
    /// `Invalid` for too many, a malformed one or a bad schedule;
    /// `Forbidden` (`CANT_MUTE`); `Unavailable` when a module fails.
    pub async fn set_notification_prefs(
        &self,
        principal: Uuid,
        asked: &contract::SetNotificationPrefs,
    ) -> Result<contract::NotificationPrefs, Error> {
        if asked.prefs.len() > contract::PREFS_MAX || asked.levels.len() > contract::PREFS_MAX {
            return Err(Error::Invalid(contract::TOO_MANY_PREFS.into()));
        }
        let mut wanted = Vec::with_capacity(asked.prefs.len());
        for p in &asked.prefs {
            let muted = match (p.muted, p.muted_until_ms) {
                (false, _) => Muted::No,
                (true, 0) => Muted::Forever,
                (true, ms) => Muted::Until(ms),
            };
            wanted.push((
                self.scope(principal, p.scope_kind, &p.scope_id).await?,
                muted,
            ));
        }
        let mut levels = Vec::with_capacity(asked.levels.len());
        for l in &asked.levels {
            let level = level_of(l.level)?;
            levels.push((
                self.scope(principal, l.scope_kind, &l.scope_id).await?,
                level,
            ));
        }
        let schedule = match &asked.dnd_schedule {
            Some(s) if s.timezone.is_empty() => {
                Some(schedule_of(s, self.timezone(principal).await?)?)
            }
            Some(s) => Some(schedule_of(s, None)?),
            None => None,
        };
        if let Some(s) = &schedule {
            let kept = self
                .readstate
                .set_schedule(principal, s)
                .await
                .map_err(unavailable)?;
            if !kept {
                return Err(Error::Invalid(contract::BAD_SCHEDULE.into()));
            }
        }
        for (scope, level) in &levels {
            self.readstate
                .set_level(principal, *scope, *level)
                .await
                .map_err(unavailable)?;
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
            levels: levels
                .into_iter()
                .map(|(scope, level)| level_to_contract(scope, level))
                .collect(),
            dnd_schedule: schedule.as_ref().map(schedule_to_contract),
        })
    }

    /// `principal`'s profile time zone, if they set one.
    async fn timezone(&self, principal: Uuid) -> Result<Option<String>, Error> {
        let mine = self
            .identity
            .store()
            .profiles(&[principal])
            .await
            .map_err(unavailable)?;
        Ok(mine.into_iter().next().map(|p| p.timezone))
    }

    /// `principal`'s mutes in force now, levels set and schedule.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn fetch_notification_prefs(
        &self,
        principal: Uuid,
    ) -> Result<contract::NotificationPrefs, Error> {
        let r = &self.readstate;
        let (mutes, levels, schedule) = tokio::try_join!(
            r.mutes(principal),
            r.levels(principal),
            r.schedule(principal)
        )
        .map_err(unavailable)?;
        Ok(contract::NotificationPrefs {
            prefs: mutes.iter().map(to_contract).collect(),
            levels: levels
                .into_iter()
                .map(|(scope, level)| level_to_contract(scope, Some(level)))
                .collect(),
            dnd_schedule: schedule.as_ref().map(schedule_to_contract),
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
