//! What people show of themselves beyond their names: a custom status
//! (slice 8.4), the person's own profile changes (3.4), presence (8.1) and
//! finding people on the server (4.7). The contract owns each rule; these
//! are the shapes the app keeps.

use kizuna_contract_identity::{people, profiles, status};

use super::{PersonId, Profile};

/// The most people one connection watches.
pub use kizuna_contract_identity::presence::WATCH_MAX as PRESENCE_WATCH_MAX;
/// Online, idle, do not disturb or offline (the contract's enum).
pub use kizuna_contract_identity::presence::{NOT_A_CHOICE, PresenceState, TOO_MANY_PEOPLE};
/// Search limits and the refusal for a bad query (the contract's).
pub use people::{BAD_QUERY, PEOPLE_MAX, PEOPLE_QUERY_MAX, PEOPLE_QUERY_MIN};

/// A custom status (the catalog's `Profile.status_text`, with its emoji
/// and expiry): shown beside the person's name until it clears itself.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CustomStatus {
    /// Empty: none.
    pub emoji: String,
    /// Empty: none.
    pub text: String,
    /// When it clears itself (Unix ms); `None`: never.
    pub expires_at_ms: Option<i64>,
}

impl CustomStatus {
    /// The contract's request message (`identity.set_status`): no emoji
    /// and no text clears the status.
    #[must_use]
    pub fn to_wire(&self) -> status::SetStatus {
        status::SetStatus {
            emoji: self.emoji.clone(),
            text: self.text.clone(),
            expires_at_ms: self.expires_at_ms.unwrap_or(0),
        }
    }

    /// Checked at `now_ms` (Unix ms) by the contract's rules, the server's
    /// own.
    ///
    /// # Errors
    /// What to show: the text too long, an emoji that isn't one, or a time
    /// past or too far ahead.
    pub fn check(&self, now_ms: i64) -> Result<(), &'static str> {
        status::checked(&self.to_wire(), now_ms).map(|_| ())
    }

    /// Still showing at `now_ms` (Unix ms): it never clears, or not yet.
    #[must_use]
    pub fn shows_at(&self, now_ms: i64) -> bool {
        self.expires_at_ms.is_none_or(|at| at > now_ms)
    }
}

/// A change to your profile (`identity.update_profile`): the contract's
/// message whole, so its fields and its rule ([`ProfilePatch::check`],
/// the contract's `checked`, the server's own) are the contract's.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProfilePatch(pub profiles::UpdateProfile);

// No floating-point field (strings, integers, booleans and bytes), so
// equality is reflexive.
impl Eq for ProfilePatch {}

impl ProfilePatch {
    /// Checked by the contract's rules.
    ///
    /// # Errors
    /// The first field that breaks its rule, or nothing to change.
    pub fn check(&self) -> Result<(), &'static str> {
        profiles::checked(&self.0).map(|_| ())
    }

    /// Settings → Profile's fields: each `Some` changes (trimmed by the contract; an empty
    /// pronouns, title or time zone clears it), each `None` stays.
    #[must_use]
    pub fn about(
        display_name: Option<String>,
        pronouns: Option<String>,
        title: Option<String>,
        timezone: Option<String>,
    ) -> Self {
        Self(profiles::UpdateProfile {
            display_name,
            pronouns,
            title,
            timezone,
            ..profiles::UpdateProfile::default()
        })
    }
}

/// Someone's presence (the catalog's `Presence`), as the server works it
/// out from their connections and their choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Presence {
    pub person: PersonId,
    pub state: PresenceState,
    /// Do not disturb until then (Unix ms); `None`: until changed.
    pub dnd_until_ms: Option<i64>,
    /// Your own only: you appear offline to everyone else.
    pub invisible: bool,
}

impl Presence {
    /// What shows for them at `now_ms` (Unix ms): their state; offline
    /// while invisible; do not disturb only until it ends (then online,
    /// as the server moves it). The rule of the catalog's
    /// `presence_indicator`; the store applies it to whoever it knows.
    #[must_use]
    pub fn shown(&self, now_ms: i64) -> PresenceState {
        match self.state {
            _ if self.invisible => PresenceState::Offline,
            PresenceState::Dnd if self.dnd_until_ms.is_some_and(|until| until <= now_ms) => {
                PresenceState::Online
            }
            PresenceState::Unspecified => PresenceState::Offline,
            state => state,
        }
    }
}

/// How a presence reads: "Online", "Idle", "Do not disturb", "Offline".
#[must_use]
pub fn presence_label(state: PresenceState) -> &'static str {
    match state {
        PresenceState::Online => "Online",
        PresenceState::Idle => "Idle",
        PresenceState::Dnd => "Do not disturb",
        PresenceState::Offline | PresenceState::Unspecified => "Offline",
    }
}

/// What `identity.set_presence` changes: the fields set; the rest stays.
/// The choice and invisible are the person's, on every device; away is
/// this device's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PresenceChange {
    /// Online, idle or do not disturb (to appear offline: `invisible`);
    /// `None`: unchanged.
    pub state: Option<PresenceState>,
    /// With do not disturb: back to online then (Unix ms); `None`: until
    /// changed.
    pub dnd_until_ms: Option<i64>,
    /// "Appear offline".
    pub invisible: Option<bool>,
    /// This device is away (no input for a while: auto-idle).
    pub away: Option<bool>,
}

impl PresenceChange {
    /// Checked as the server does.
    ///
    /// # Errors
    /// Offline asked for as a state ([`NOT_A_CHOICE`]).
    pub fn check(&self) -> Result<(), &'static str> {
        match self.state {
            Some(PresenceState::Offline) => Err(NOT_A_CHOICE),
            _ => Ok(()),
        }
    }
}

/// Someone found by a search (`identity.search_people`): their profile,
/// and, when the search named a workspace, whether they are in it or
/// invited to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonFound {
    pub profile: Profile,
    pub member: bool,
    pub invited: bool,
}

/// `raw` as the server searches it: trimmed, without a leading `@`.
///
/// # Errors
/// Shorter than [`PEOPLE_QUERY_MIN`] or longer than [`PEOPLE_QUERY_MAX`]
/// ([`BAD_QUERY`]).
pub fn people_query(raw: &str) -> Result<&str, &'static str> {
    people::query(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Id;

    #[test]
    fn presence_shows_as_the_catalog_says() {
        let p = |state, dnd_until_ms, invisible| Presence {
            person: Id::from_u128(1),
            state,
            dnd_until_ms,
            invisible,
        };
        assert_eq!(
            p(PresenceState::Online, None, false).shown(0),
            PresenceState::Online
        );
        assert_eq!(
            p(PresenceState::Online, None, true).shown(0),
            PresenceState::Offline,
            "invisible"
        );
        assert_eq!(
            p(PresenceState::Dnd, Some(10), false).shown(5),
            PresenceState::Dnd
        );
        assert_eq!(
            p(PresenceState::Dnd, Some(10), false).shown(10),
            PresenceState::Online,
            "over"
        );
        assert_eq!(
            p(PresenceState::Dnd, None, false).shown(i64::MAX),
            PresenceState::Dnd,
            "until changed"
        );
        assert_eq!(presence_label(PresenceState::Dnd), "Do not disturb");
        assert_eq!(
            PresenceChange {
                state: Some(PresenceState::Offline),
                ..PresenceChange::default()
            }
            .check(),
            Err(NOT_A_CHOICE)
        );
    }

    #[test]
    fn statuses_and_profile_changes_follow_the_contract() {
        let mut s = CustomStatus {
            emoji: "🎧".into(),
            text: "Heads down".into(),
            expires_at_ms: Some(1_000),
        };
        assert!(s.shows_at(999) && !s.shows_at(1_000));
        assert_eq!(s.to_wire().expires_at_ms, 1_000);
        s.text = "x".repeat(101);
        assert_eq!(s.check(0), Err(status::STATUS_TOO_LONG));
        assert_eq!(
            ProfilePatch::default().check(),
            Err(profiles::NOTHING_TO_CHANGE)
        );
        let named = ProfilePatch(profiles::UpdateProfile {
            display_name: Some("Ada".into()),
            ..profiles::UpdateProfile::default()
        });
        assert_eq!(named.check(), Ok(()));
        assert_eq!(people_query(" @ada "), Ok("ada"));
        assert_eq!(people_query("a"), Err(BAD_QUERY));
    }
}
