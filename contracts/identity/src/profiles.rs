//! Profiles (slice 6.1; editing slice 3.4): the protobuf payloads of
//! `identity.fetch_profiles`, `identity.update_profile` and
//! `identity.profile_updated`, from `proto/kizuna/identity/v1/profiles.proto`,
//! and the rules a profile's fields follow, which the apps and the server
//! both check ([`checked`]).

use kizuna_contract_envelope::text::line;

pub use super::generated::{FetchProfiles, Profile, ProfileUpdated, Profiles, UpdateProfile};
pub use prost::Message;

/// `Command.type`: [`FetchProfiles`] → [`Profiles`].
pub const FETCH_PROFILES: &str = "identity.fetch_profiles";
/// `Command.type`: [`UpdateProfile`] → [`Profile`] (yours).
pub const UPDATE_PROFILE: &str = "identity.update_profile";
/// `Event.type`: [`ProfileUpdated`].
pub const PROFILE_UPDATED: &str = "identity.profile_updated";
/// The `Any` type of a [`Profiles`] reply.
pub const PROFILES_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.Profiles";
/// The `Any` type of a [`Profile`] reply.
pub const PROFILE_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.Profile";
/// The most ids one [`FetchProfiles`] may ask for (a history page's
/// authors fit easily).
pub const PROFILES_MAX: usize = 100;
/// Asked for more than [`PROFILES_MAX`] ids.
pub const TOO_MANY_PROFILES: &str = "Too many people at once.";

/// The longest display name, in characters.
pub const DISPLAY_NAME_MAX: usize = 64;
/// The longest pronouns, in characters.
pub const PRONOUNS_MAX: usize = 32;
/// The longest title, in characters.
pub const TITLE_MAX: usize = 64;
/// The longest time zone name, in characters.
pub const TIMEZONE_MAX: usize = 64;
/// The palette's size: colours 0 to 15.
pub const PICTURE_COLOURS: u32 = 16;

/// A blank display name.
pub const NAME_EMPTY: &str = "Enter a name.";
/// Past [`DISPLAY_NAME_MAX`].
pub const NAME_TOO_LONG: &str = "Keep your name to 64 characters or fewer.";
/// Past [`PRONOUNS_MAX`].
pub const PRONOUNS_TOO_LONG: &str = "Keep your pronouns to 32 characters or fewer.";
/// Past [`TITLE_MAX`].
pub const TITLE_TOO_LONG: &str = "Keep your title to 64 characters or fewer.";
/// Not a time zone name.
pub const BAD_TIMEZONE: &str = "Choose a time zone from the list.";
/// Not 0 to 15, or set and cleared at once.
pub const BAD_COLOUR: &str = "Choose a colour from the list.";
/// Nothing to change.
pub const NOTHING_TO_CHANGE: &str = "Nothing to change.";
/// Not an avatar picture the caller uploaded (11.5), or set and cleared at
/// once.
pub const BAD_AVATAR: &str = "This picture can't be used. Upload it again.";

/// A profile change as kept: each field `Some` is changed (`Some(None)`:
/// removed), the rest kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileChange {
    pub display_name: Option<String>,
    pub pronouns: Option<Option<String>>,
    pub title: Option<Option<String>>,
    pub timezone: Option<Option<String>>,
    pub picture_colour: Option<Option<u32>>,
    /// The profile picture (11.5): `Some(None)` removes it; the id (16
    /// bytes) is checked by the server against its uploads.
    pub avatar: Option<Option<[u8; 16]>>,
}

/// `asked` checked and trimmed.
///
/// # Errors
/// The first field that breaks its rule, with what to show; or
/// [`NOTHING_TO_CHANGE`].
pub fn checked(asked: &UpdateProfile) -> Result<ProfileChange, &'static str> {
    let optional = |raw: Option<&String>, max, too_long| -> Result<_, &'static str> {
        raw.map(|r| line(r, max, too_long).map(|t| (!t.is_empty()).then_some(t)))
            .transpose()
    };
    let display_name = match &asked.display_name {
        Some(raw) => {
            let name = line(raw, DISPLAY_NAME_MAX, NAME_TOO_LONG)?;
            if name.is_empty() {
                return Err(NAME_EMPTY);
            }
            Some(name)
        }
        None => None,
    };
    let timezone = optional(asked.timezone.as_ref(), TIMEZONE_MAX, BAD_TIMEZONE)?;
    if let Some(Some(tz)) = &timezone
        && !timezone_ok(tz)
    {
        return Err(BAD_TIMEZONE);
    }
    let picture_colour = match (asked.picture_colour, asked.clear_picture_colour) {
        (Some(_), true) => return Err(BAD_COLOUR),
        (Some(c), false) if c >= PICTURE_COLOURS => return Err(BAD_COLOUR),
        (Some(c), false) => Some(Some(c)),
        (None, true) => Some(None),
        (None, false) => None,
    };
    let avatar = match (asked.avatar_id.as_slice(), asked.clear_avatar) {
        ([], false) => None,
        ([], true) => Some(None),
        (id, false) => Some(Some(<[u8; 16]>::try_from(id).map_err(|_| BAD_AVATAR)?)),
        (_, true) => return Err(BAD_AVATAR),
    };
    let change = ProfileChange {
        avatar,
        display_name,
        pronouns: optional(asked.pronouns.as_ref(), PRONOUNS_MAX, PRONOUNS_TOO_LONG)?,
        title: optional(asked.title.as_ref(), TITLE_MAX, TITLE_TOO_LONG)?,
        timezone,
        picture_colour,
    };
    if change == ProfileChange::default() {
        return Err(NOTHING_TO_CHANGE);
    }
    Ok(change)
}

/// Shaped like an IANA time zone name: `UTC`, or two or three parts
/// joined by `/`, each starting with a letter and holding letters, digits,
/// `_`, `-` and `+` ("America/Argentina/Buenos_Aires", "Etc/GMT+5"). The
/// apps carry the time zone database and offer only its names; the server
/// keeps the name, never works out times with it.
#[must_use]
pub fn timezone_ok(tz: &str) -> bool {
    if tz == "UTC" {
        return true;
    }
    let parts: Vec<&str> = tz.split('/').collect();
    (2..=3).contains(&parts.len())
        && parts.iter().all(|p| {
            p.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-+".contains(c))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(f: impl FnOnce(&mut UpdateProfile)) -> UpdateProfile {
        let mut a = UpdateProfile::default();
        f(&mut a);
        a
    }

    #[test]
    fn each_field_set_is_checked_and_the_rest_kept() {
        let change = checked(&asked(|a| {
            a.display_name = Some("  Mei Chen ".into());
            a.pronouns = Some("she/her".into());
            a.title = Some(String::new());
            a.timezone = Some("Asia/Taipei".into());
            a.picture_colour = Some(15);
        }))
        .unwrap();
        assert_eq!(
            change,
            ProfileChange {
                display_name: Some("Mei Chen".into()),
                pronouns: Some(Some("she/her".into())),
                title: Some(None),
                timezone: Some(Some("Asia/Taipei".into())),
                picture_colour: Some(Some(15)),
                avatar: None,
            }
        );
        let cleared = checked(&asked(|a| a.clear_picture_colour = true)).unwrap();
        assert_eq!(cleared.picture_colour, Some(None));
        assert_eq!(cleared.display_name, None);
        // A picture (11.5): an id of 16 bytes, or removed.
        let pictured = checked(&asked(|a| a.avatar_id = vec![7; 16])).unwrap();
        assert_eq!(pictured.avatar, Some(Some([7; 16])));
        let unpictured = checked(&asked(|a| a.clear_avatar = true)).unwrap();
        assert_eq!(unpictured.avatar, Some(None));
    }

    #[test]
    fn what_breaks_a_rule_is_refused() {
        let refused = |f: fn(&mut UpdateProfile)| checked(&asked(f)).unwrap_err();
        assert_eq!(refused(|_| {}), NOTHING_TO_CHANGE);
        assert_eq!(refused(|a| a.display_name = Some("   ".into())), NAME_EMPTY);
        assert_eq!(
            refused(|a| a.display_name = Some("x".repeat(65))),
            NAME_TOO_LONG
        );
        assert!(checked(&asked(|a| a.display_name = Some("Ada\u{202E}".into()))).is_err());
        assert!(checked(&asked(|a| a.display_name = Some("A\nB".into()))).is_err());
        assert_eq!(
            refused(|a| a.pronouns = Some("x".repeat(33))),
            PRONOUNS_TOO_LONG
        );
        assert_eq!(refused(|a| a.title = Some("x".repeat(65))), TITLE_TOO_LONG);
        assert_eq!(refused(|a| a.picture_colour = Some(16)), BAD_COLOUR);
        assert_eq!(refused(|a| a.avatar_id = vec![1; 3]), BAD_AVATAR);
        assert_eq!(
            refused(|a| {
                a.avatar_id = vec![1; 16];
                a.clear_avatar = true;
            }),
            BAD_AVATAR
        );
        assert_eq!(
            refused(|a| {
                a.picture_colour = Some(1);
                a.clear_picture_colour = true;
            }),
            BAD_COLOUR
        );
        for tz in [
            "Taipei",
            "asia/../etc",
            "Asia/",
            "/Asia",
            "Asia/Tai pei",
            "1Asia/X",
            "A/B/C/D",
        ] {
            assert!(!timezone_ok(tz), "{tz}");
        }
        for tz in [
            "UTC",
            "Asia/Taipei",
            "America/Argentina/Buenos_Aires",
            "Etc/GMT+5",
            "America/Port-au-Prince",
        ] {
            assert!(timezone_ok(tz), "{tz}");
        }
    }
}
