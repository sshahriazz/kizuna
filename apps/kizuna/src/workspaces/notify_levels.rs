//! Levels and the do not disturb schedule (slice 13.3; docs/02 §9.50), and
//! the email digest's setting (13.4), as the contract carries them: the
//! conversions [`super::mutes`] sets and fetches with. The decision itself
//! is readstate's ([`kizuna_module_readstate::Hush`]).

use kizuna_contract_readstate as contract;
use kizuna_module_readstate::{Digest, Level, Schedule, Scope};

use super::{Error, MALFORMED};

/// The time zone a schedule without one (and without a profile time zone)
/// keeps.
pub const UTC: &str = "UTC";

/// `scope` as the contract carries it.
pub(super) fn scope_to_contract(scope: Scope) -> (contract::ScopeKind, Vec<u8>) {
    match scope {
        Scope::Global => (contract::ScopeKind::Global, Vec::new()),
        Scope::Workspace(id) => (contract::ScopeKind::Workspace, id.as_bytes().to_vec()),
        Scope::Channel(id) => (contract::ScopeKind::Channel, id.as_bytes().to_vec()),
    }
}

/// An asked level: `None` goes back to the default.
///
/// # Errors
/// `Invalid` (`MALFORMED`) for a level the contract doesn't have.
pub(super) fn level_of(asked: i32) -> Result<Option<Level>, Error> {
    match contract::NotifyLevel::try_from(asked) {
        Ok(contract::NotifyLevel::Default) => Ok(None),
        Ok(contract::NotifyLevel::All) => Ok(Some(Level::All)),
        Ok(contract::NotifyLevel::Mentions) => Ok(Some(Level::Mentions)),
        Ok(contract::NotifyLevel::Nothing) => Ok(Some(Level::Nothing)),
        Err(_) => Err(Error::Invalid(MALFORMED.into())),
    }
}

/// A level kept (`None`: the default) for `scope`, on the wire.
pub(super) fn level_to_contract(scope: Scope, level: Option<Level>) -> contract::LevelPref {
    let (kind, id) = scope_to_contract(scope);
    let level = match level {
        None => contract::NotifyLevel::Default,
        Some(Level::All) => contract::NotifyLevel::All,
        Some(Level::Mentions) => contract::NotifyLevel::Mentions,
        Some(Level::Nothing) => contract::NotifyLevel::Nothing,
    };
    contract::LevelPref {
        scope_kind: kind.into(),
        scope_id: id,
        level: level.into(),
    }
}

/// An asked schedule, checked ([`contract::schedule_ok`]); an empty time
/// zone becomes `timezone` (the person's), or UTC.
///
/// # Errors
/// `Invalid` (`BAD_SCHEDULE`).
pub(super) fn schedule_of(
    asked: &contract::DndSchedule,
    timezone: Option<String>,
) -> Result<Schedule, Error> {
    contract::schedule_ok(asked).map_err(|e| Error::Invalid(e.into()))?;
    let minutes =
        |m: u32| i32::try_from(m).map_err(|_| Error::Invalid(contract::BAD_SCHEDULE.into()));
    Ok(Schedule {
        enabled: asked.enabled,
        from: minutes(asked.from_minute)?,
        to: minutes(asked.to_minute)?,
        days: minutes(asked.days)?,
        urgent: asked.urgent_bypass,
        timezone: if asked.timezone.is_empty() {
            timezone
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| UTC.into())
        } else {
            asked.timezone.clone()
        },
    })
}

/// An asked digest setting: `None` leaves it unchanged.
///
/// # Errors
/// `Invalid` (`MALFORMED`) for one the contract doesn't have.
pub(super) fn digest_of(asked: i32) -> Result<Option<Digest>, Error> {
    match contract::EmailDigest::try_from(asked) {
        Ok(contract::EmailDigest::Unspecified) => Ok(None),
        Ok(contract::EmailDigest::Never) => Ok(Some(Digest::Never)),
        Ok(contract::EmailDigest::Daily) => Ok(Some(Digest::Daily)),
        Ok(contract::EmailDigest::Weekly) => Ok(Some(Digest::Weekly)),
        Err(_) => Err(Error::Invalid(MALFORMED.into())),
    }
}

/// A digest setting on the wire.
pub(super) fn digest_to_contract(d: Digest) -> contract::EmailDigest {
    match d {
        Digest::Never => contract::EmailDigest::Never,
        Digest::Daily => contract::EmailDigest::Daily,
        Digest::Weekly => contract::EmailDigest::Weekly,
    }
}

/// A kept schedule on the wire.
pub(super) fn schedule_to_contract(s: &Schedule) -> contract::DndSchedule {
    let unsigned = |v: i32| u32::try_from(v).unwrap_or(0);
    contract::DndSchedule {
        enabled: s.enabled,
        from_minute: unsigned(s.from),
        to_minute: unsigned(s.to),
        days: unsigned(s.days),
        urgent_bypass: s.urgent,
        timezone: s.timezone.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_and_schedules_cross_the_wire_both_ways() {
        for (asked, kept) in [
            (contract::NotifyLevel::Default, None),
            (contract::NotifyLevel::All, Some(Level::All)),
            (contract::NotifyLevel::Mentions, Some(Level::Mentions)),
            (contract::NotifyLevel::Nothing, Some(Level::Nothing)),
        ] {
            assert_eq!(level_of(asked.into()).unwrap(), kept);
            assert_eq!(level_to_contract(Scope::Global, kept).level(), asked);
        }
        assert!(matches!(level_of(9), Err(Error::Invalid(_))));
        for d in [Digest::Never, Digest::Daily, Digest::Weekly] {
            assert_eq!(digest_of(digest_to_contract(d).into()).unwrap(), Some(d));
        }
        assert_eq!(digest_of(0).unwrap(), None);
        assert!(matches!(digest_of(7), Err(Error::Invalid(_))));

        let asked = contract::DndSchedule {
            enabled: true,
            from_minute: 18 * 60,
            to_minute: 9 * 60,
            days: 0b1_1111,
            urgent_bypass: true,
            timezone: String::new(),
        };
        let kept = schedule_of(&asked, Some("Asia/Tokyo".into())).unwrap();
        assert_eq!(kept.timezone, "Asia/Tokyo");
        assert_eq!(
            schedule_of(&asked, Some(String::new())).unwrap().timezone,
            UTC
        );
        assert_eq!(schedule_of(&asked, None).unwrap().timezone, UTC);
        let back = schedule_to_contract(&kept);
        assert_eq!(
            (back.from_minute, back.to_minute, back.days),
            (1080, 540, 31)
        );
        assert!(back.urgent_bypass && back.enabled);
        let bad = contract::DndSchedule {
            from_minute: 2000,
            ..asked
        };
        assert!(matches!(schedule_of(&bad, None), Err(Error::Invalid(_))));
    }
}
