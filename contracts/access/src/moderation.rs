//! Moderation (slice 10.4): the payloads of
//! `proto/kizuna/access/v1/moderation.proto` (the op table is there) and
//! the rules the apps and the server both apply: the durations offered,
//! the automod word list, and what counts as a link or a listed word.

pub use super::generated::{
    AutomodRules, Ban, BanMember, Bans, DeleteWindow, EndTimeout, FetchAutomodRules, FetchBans,
    Timeout, TimeoutFor, TimeoutMember, UnbanMember, UpdateAutomod,
};

/// `Command.type`: [`BanMember`] → [`Ban`].
pub const BAN_MEMBER: &str = "access.ban_member";
/// `Command.type`: [`UnbanMember`] → [`Ban`].
pub const UNBAN_MEMBER: &str = "access.unban_member";
/// `Command.type`: [`TimeoutMember`] → [`Timeout`].
pub const TIMEOUT_MEMBER: &str = "access.timeout_member";
/// `Command.type`: [`EndTimeout`] → [`Timeout`].
pub const END_TIMEOUT: &str = "access.end_timeout";
/// `Command.type`: [`FetchBans`] → [`Bans`].
pub const FETCH_BANS: &str = "access.fetch_bans";
/// `Command.type`: [`FetchAutomodRules`] → [`AutomodRules`].
pub const FETCH_AUTOMOD_RULES: &str = "access.fetch_automod_rules";
/// `Command.type`: [`UpdateAutomod`] → [`AutomodRules`].
pub const UPDATE_AUTOMOD: &str = "access.update_automod";

/// `Event.type`: [`Ban`].
pub const MEMBER_BANNED: &str = "access.member_banned";
/// `Event.type`: [`Ban`] (lifted).
pub const MEMBER_UNBANNED: &str = "access.member_unbanned";
/// `Event.type`: [`Timeout`].
pub const MEMBER_TIMED_OUT: &str = "access.member_timed_out";
/// `Event.type`: [`Timeout`] (`until_ms` 0).
pub const TIMEOUT_ENDED: &str = "access.timeout_ended";
/// `Event.type`: [`AutomodRules`].
pub const AUTOMOD_UPDATED: &str = "access.automod_updated";

/// [`Ban`] as the reply's `Any`.
pub const BAN_TYPE: &str = "type.googleapis.com/kizuna.access.v1.Ban";
/// [`Bans`] as the reply's `Any`.
pub const BANS_TYPE: &str = "type.googleapis.com/kizuna.access.v1.Bans";
/// [`Timeout`] as the reply's `Any`.
pub const TIMEOUT_TYPE: &str = "type.googleapis.com/kizuna.access.v1.Timeout";
/// [`AutomodRules`] as the reply's `Any`.
pub const AUTOMOD_RULES_TYPE: &str = "type.googleapis.com/kizuna.access.v1.AutomodRules";

/// The longest reason, in characters.
pub const REASON_MAX: usize = 512;
/// A ban deletes at most this many of the person's messages.
pub const BAN_DELETES_MAX: usize = 1_000;
/// A new community's link block (owner decision Q4: the first 10 minutes).
pub const NEW_MEMBER_MINUTES_DEFAULT: u32 = 10;
/// The longest "new member" time, in minutes (a week).
pub const NEW_MEMBER_MINUTES_MAX: u32 = 10_080;
/// The most words the filter lists.
pub const WORDS_MAX: usize = 200;
/// The longest listed word, in characters.
pub const WORD_MAX: usize = 64;

/// Without ban_members.
pub const NO_BAN: &str = "You can't ban people here.";
/// Without timeout_members.
pub const NO_TIMEOUT: &str = "You can't time people out here.";
/// The owner, yourself, or someone at or above you.
pub const SANCTION_ABOVE: &str = "You can only act on people below you.";
/// No duration, or one not offered.
pub const BAD_DURATION: &str = "Choose 60 seconds, 5 minutes, an hour, a day or a week.";
/// Past [`REASON_MAX`].
pub const REASON_TOO_LONG: &str = "Keep the reason to 512 characters or fewer.";
/// Unbanning or ending a timeout for someone who has none: nothing to do
/// (answered as unchanged, not refused).
pub const NOT_BANNED: &str = "They aren't banned.";
/// Reading or changing automod without the capability.
pub const NO_AUTOMOD: &str = "Only moderators can see or change automod.";
/// A word list past the limits.
pub const BAD_WORDS: &str = "List at most 200 words of 1 to 64 characters.";
/// A new-member time out of range.
pub const BAD_NEW_MEMBER_MINUTES: &str = "New members are new for 1 minute to a week.";
/// A link from a new member, refused.
pub const NO_LINKS_YET: &str = "New members can't post links yet. Try again in a few minutes.";
/// Refused while timed out.
pub const TIMED_OUT: &str = "You're timed out here for now.";
/// Half a cursor.
pub const BAD_CURSOR: &str = "Give both parts of the cursor, or neither.";

/// How far back [`DeleteWindow`] reaches, in milliseconds (`None`: none).
#[must_use]
pub const fn delete_window_ms(window: DeleteWindow) -> Option<i64> {
    const HOUR: i64 = 3_600_000;
    match window {
        DeleteWindow::None => None,
        DeleteWindow::Hour => Some(HOUR),
        DeleteWindow::Day => Some(24 * HOUR),
        DeleteWindow::Week => Some(7 * 24 * HOUR),
    }
}

/// How long [`TimeoutFor`] lasts, in milliseconds.
///
/// # Errors
/// [`BAD_DURATION`] for unspecified.
pub fn timeout_ms(duration: TimeoutFor) -> Result<i64, &'static str> {
    const MINUTE: i64 = 60_000;
    match duration {
        TimeoutFor::Minute => Ok(MINUTE),
        TimeoutFor::FiveMinutes => Ok(5 * MINUTE),
        TimeoutFor::Hour => Ok(60 * MINUTE),
        TimeoutFor::Day => Ok(24 * 60 * MINUTE),
        TimeoutFor::Week => Ok(7 * 24 * 60 * MINUTE),
        TimeoutFor::Unspecified => Err(BAD_DURATION),
    }
}

/// The word list as kept: trimmed, lowercase, without repeats, in order.
///
/// # Errors
/// [`BAD_WORDS`] past the limits, or for an empty word.
pub fn checked_words(words: &[String]) -> Result<Vec<String>, &'static str> {
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    for w in words {
        let w = w.trim().to_lowercase();
        if w.is_empty() || w.chars().count() > WORD_MAX {
            return Err(BAD_WORDS);
        }
        if !out.contains(&w) {
            out.push(w);
        }
    }
    if out.len() > WORDS_MAX {
        return Err(BAD_WORDS);
    }
    Ok(out)
}

/// Whether `text` carries a link: a web address (`http://`, `https://`,
/// `www.`) or something written as `name.tld/…`.
#[must_use]
pub fn has_link(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.contains("http://") || lower.contains("https://") || lower.contains("www.") {
        return true;
    }
    lower.split_whitespace().any(|w| {
        w.split_once('/').is_some_and(|(host, _)| {
            host.rsplit_once('.').is_some_and(|(name, tld)| {
                !name.is_empty() && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
            })
        })
    })
}

/// The first of `words` (as [`checked_words`] keeps them) that `text`
/// has as a whole word, ignoring case.
#[must_use]
pub fn listed_word<'a>(text: &str, words: &'a [String]) -> Option<&'a str> {
    if words.is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    let in_text: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .collect();
    words.iter().map(String::as_str).find(|w| {
        if w.contains(char::is_whitespace) {
            lower.contains(w)
        } else {
            in_text.contains(w)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_the_offered_ones() {
        assert_eq!(timeout_ms(TimeoutFor::Minute), Ok(60_000));
        assert_eq!(timeout_ms(TimeoutFor::Week), Ok(604_800_000));
        assert_eq!(timeout_ms(TimeoutFor::Unspecified), Err(BAD_DURATION));
        assert_eq!(delete_window_ms(DeleteWindow::None), None);
        assert_eq!(delete_window_ms(DeleteWindow::Day), Some(86_400_000));
    }

    #[test]
    fn words_are_kept_lowercase_once() {
        let words = ["Spam ".into(), "spam".into(), "Buy now".into()];
        assert_eq!(
            checked_words(&words),
            Ok(vec!["spam".to_owned(), "buy now".to_owned()])
        );
        assert_eq!(checked_words(&[" ".into()]), Err(BAD_WORDS));
        let many: Vec<String> = (0..=WORDS_MAX).map(|i| format!("w{i}")).collect();
        assert_eq!(checked_words(&many), Err(BAD_WORDS));
    }

    #[test]
    fn links_and_words_are_found() {
        for text in [
            "see https://example.com",
            "WWW.example.org",
            "go to example.com/path now",
        ] {
            assert!(has_link(text), "{text}");
        }
        for text in ["no links here", "a.b is fine", "1/2 cup", "end."] {
            assert!(!has_link(text), "{text}");
        }
        let words = checked_words(&["spam".into(), "buy now".into()]).unwrap();
        assert_eq!(listed_word("Total SPAM!", &words), Some("spam"));
        assert_eq!(listed_word("spammer", &words), None);
        assert_eq!(listed_word("please Buy Now", &words), Some("buy now"));
    }
}
