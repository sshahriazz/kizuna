//! Custom status (slice 8.4): the payload of `identity.set_status` and the
//! rules it follows, which the apps and the server both check
//! ([`checked`]). The status rides on `Profile.status`, so whoever sees
//! someone's profile sees their status, and `identity.profile_updated`
//! tells them when it changes.

use kizuna_contract_envelope::text::line;

pub use super::generated::{CustomStatus, SetStatus};

/// `Command.type`: [`SetStatus`] → `Profile` (yours).
pub const SET_STATUS: &str = "identity.set_status";

/// The longest status text, in characters.
pub const STATUS_TEXT_MAX: usize = 100;
/// The longest status emoji, in characters (an emoji with its modifiers,
/// or a `:shortcode:`).
pub const STATUS_EMOJI_MAX: usize = 32;
/// The furthest a status may clear itself ("this week", with a day to
/// spare for time zones).
pub const STATUS_EXPIRY_MAX_DAYS: i64 = 8;

/// Past [`STATUS_TEXT_MAX`].
pub const STATUS_TOO_LONG: &str = "Keep your status to 100 characters or fewer.";
/// Not one emoji.
pub const BAD_STATUS_EMOJI: &str = "Choose an emoji from the list.";
/// Past, or too far ahead.
pub const BAD_STATUS_EXPIRY: &str = "Choose when your status clears from the list.";

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// A status as kept: `None` clears it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusChange {
    /// Empty: none.
    pub emoji: String,
    /// Empty: none.
    pub text: String,
    /// `None`: never clears.
    pub expires_at_ms: Option<i64>,
}

/// `asked` checked and trimmed, at `now_ms`: `None` when it clears the
/// status (no emoji, no text).
///
/// # Errors
/// What to show: the text too long, an emoji that isn't one, or a time
/// past or more than [`STATUS_EXPIRY_MAX_DAYS`] ahead.
pub fn checked(asked: &SetStatus, now_ms: i64) -> Result<Option<StatusChange>, &'static str> {
    let text = line(&asked.text, STATUS_TEXT_MAX, STATUS_TOO_LONG)?;
    let emoji = asked.emoji.trim();
    if emoji.chars().count() > STATUS_EMOJI_MAX
        || emoji.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(BAD_STATUS_EMOJI);
    }
    if emoji.is_empty() && text.is_empty() {
        return Ok(None);
    }
    let expires_at_ms = match asked.expires_at_ms {
        0 => None,
        at if at > now_ms && at <= now_ms.saturating_add(STATUS_EXPIRY_MAX_DAYS * DAY_MS) => {
            Some(at)
        }
        _ => return Err(BAD_STATUS_EXPIRY),
    };
    Ok(Some(StatusChange {
        emoji: emoji.to_owned(),
        text,
        expires_at_ms,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn asked(emoji: &str, text: &str, expires_at_ms: i64) -> SetStatus {
        SetStatus {
            emoji: emoji.into(),
            text: text.into(),
            expires_at_ms,
        }
    }

    #[test]
    fn a_status_is_trimmed_and_kept() {
        let kept = checked(&asked(" 🌴 ", "  On holiday ", NOW + 1_000), NOW).unwrap();
        assert_eq!(
            kept,
            Some(StatusChange {
                emoji: "🌴".into(),
                text: "On holiday".into(),
                expires_at_ms: Some(NOW + 1_000),
            })
        );
        let only_emoji = checked(&asked("👩🏽‍💻", "", 0), NOW).unwrap().unwrap();
        assert_eq!(only_emoji.expires_at_ms, None);
        assert!(checked(&asked(":calendar:", "In a meeting", 0), NOW).is_ok());
    }

    #[test]
    fn nothing_clears_it() {
        assert_eq!(checked(&asked("", "   ", 0), NOW), Ok(None));
        // A clear needs no time.
        assert_eq!(checked(&asked("", "", 5), NOW), Ok(None));
    }

    #[test]
    fn a_bad_status_is_refused() {
        let long = "a".repeat(STATUS_TEXT_MAX + 1);
        assert_eq!(checked(&asked("", &long, 0), NOW), Err(STATUS_TOO_LONG));
        assert!(checked(&asked("", &"a".repeat(STATUS_TEXT_MAX), 0), NOW).is_ok());
        assert_eq!(checked(&asked("a b", "", 0), NOW), Err(BAD_STATUS_EMOJI));
        assert_eq!(
            checked(&asked(&"x".repeat(STATUS_EMOJI_MAX + 1), "", 0), NOW),
            Err(BAD_STATUS_EMOJI)
        );
        assert_eq!(checked(&asked("🌴", "", NOW), NOW), Err(BAD_STATUS_EXPIRY));
        assert_eq!(checked(&asked("🌴", "", -1), NOW), Err(BAD_STATUS_EXPIRY));
        let furthest = NOW + STATUS_EXPIRY_MAX_DAYS * DAY_MS;
        assert!(checked(&asked("🌴", "", furthest), NOW).is_ok());
        assert_eq!(
            checked(&asked("🌴", "", furthest + 1), NOW),
            Err(BAD_STATUS_EXPIRY)
        );
    }
}
