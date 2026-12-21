//! Invites (slice 4.2): codes, links, the choices a new invite offers, and
//! the JSON preview shown before signing in (`GET` [`PREVIEW_PATH`]).
//!
//! A code is 12 characters of Crockford base32: 60 random bits, so a code
//! can't be guessed (docs/03 §5.2 asks ≥ 59), case-insensitive, without
//! letters that look like digits. People see it as `XXXX-XXXX-XXXX`; it is
//! stored and sent without dashes. A link is `<server>/invite/<code>`.

use serde::{Deserialize, Serialize};

/// `GET` `/v1/invites/{code}` (no session): an [`InvitePreview`], or an
/// [`InviteError`] (404 unknown, 429 too many).
pub const PREVIEW_PATH: &str = "/v1/invites/{code}";
/// The preview's URL for `code` under the server's base URL.
#[must_use]
pub fn preview_url(base: &str, code: &str) -> String {
    format!(
        "{}{}",
        base.trim_end_matches('/'),
        PREVIEW_PATH.replace("{code}", code)
    )
}

/// Characters in a code.
pub const CODE_LEN: usize = 12;
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// How long a new invite works, in seconds, in the order menus show them;
/// 0 is never.
pub const EXPIRY_CHOICES: [u32; 5] = [1_800, 3_600, 86_400, 604_800, 0];
/// How many people may join with one, in menu order; 0 is no limit.
pub const MAX_USES_CHOICES: [u32; 6] = [0, 1, 5, 10, 25, 100];

/// A new invite's expiry (seconds, 0 never) and most uses (0 no limit)
/// in a workspace of `kind` (owner decision 2026-12-05): a team 7 days and
/// 25 people, a community 7 days and no limit (it grows by sharing links).
/// The forms start here; any offered choice may be picked.
#[must_use]
pub fn defaults(kind: crate::Kind) -> (u32, u32) {
    match kind {
        crate::Kind::Community => (604_800, 0),
        crate::Kind::Team | crate::Kind::Unspecified => (604_800, 25),
    }
}

/// "30 minutes", "1 hour", "1 day", "7 days", "Never".
#[must_use]
pub fn expiry_label(seconds: u32) -> String {
    match seconds {
        0 => "Never".to_owned(),
        s if s % 86_400 == 0 => plural(s / 86_400, "day"),
        s if s % 3_600 == 0 => plural(s / 3_600, "hour"),
        s => plural(s / 60, "minute"),
    }
}

/// "No limit", "1 use", "25 uses".
#[must_use]
pub fn max_uses_label(max: u32) -> String {
    match max {
        0 => "No limit".to_owned(),
        n => plural(n, "use"),
    }
}

/// How long until an invite expiring at `at_ms` does, from `now_ms`
/// (Unix milliseconds): "20 minutes" (rounded up), "3 hours", "7 days"
/// (to the nearest); `None` once it has. The join screen and the Invites
/// page both say it this way.
#[must_use]
pub fn time_left(at_ms: i64, now_ms: i64) -> Option<String> {
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    let left = at_ms.saturating_sub(now_ms);
    if left <= 0 {
        return None;
    }
    let minutes = left.saturating_add(MINUTE - 1) / MINUTE;
    let hours = left.saturating_add(HOUR / 2) / HOUR;
    let (n, unit) = if minutes < 60 {
        (minutes, "minute")
    } else if hours < 24 {
        (hours, "hour")
    } else {
        (left.saturating_add(DAY / 2) / DAY, "day")
    };
    Some(plural(u32::try_from(n).unwrap_or(u32::MAX), unit))
}

fn plural(n: u32, unit: &str) -> String {
    if n == 1 {
        format!("1 {unit}")
    } else {
        format!("{n} {unit}s")
    }
}

/// A code from 8 random bytes (the low 60 bits of them).
#[must_use]
pub fn code_from(random: [u8; 8]) -> String {
    let mut bits = u64::from_le_bytes(random);
    (0..CODE_LEN)
        .map(|_| {
            let c = ALPHABET[(bits & 31) as usize];
            bits >>= 5;
            char::from(c)
        })
        .collect()
}

/// `ABCD-EFGH-JKMN`, as people see and type it.
#[must_use]
pub fn display_code(code: &str) -> String {
    let chars: Vec<char> = code.chars().collect();
    chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// The link people share: `<server>/invite/ABCD-EFGH-JKMN`.
#[must_use]
pub fn invite_link(server: &str, code: &str) -> String {
    format!(
        "{}/invite/{}",
        server.trim_end_matches('/'),
        display_code(code)
    )
}

/// What typed text says, as far as it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// A whole code, canonical (upper case, no dashes).
    Code(String),
    /// Not finished: fine while typing; on Enter, this is what's missing.
    Incomplete(&'static str),
    /// Wrong, whatever comes next.
    Wrong(&'static str),
}

pub const EMPTY: &str = "Paste the invite link, or type its code.";
pub const NOT_A_LINK: &str =
    "That isn't an invite link. They look like https://chat.example.org/invite/8XK2-PQ7M-4D9R.";
pub const CODE_SHAPE: &str = "An invite code has 12 letters and digits, like 8XK2-PQ7M-4D9R.";
pub const CODE_CHARACTERS: &str = "Invite codes have only letters, digits and dashes.";

/// Reads an invite link (`…/invite/<code>`) or a bare code. Crockford's
/// look-alikes are forgiven: I and L read as 1, O as 0.
#[must_use]
pub fn parse(input: &str) -> Parsed {
    let input = input.trim();
    if input.is_empty() {
        return Parsed::Incomplete(EMPTY);
    }
    // ASCII lower-casing keeps byte offsets, so `at` indexes `input` too.
    let lower = input.to_ascii_lowercase();
    let code = if lower.starts_with("http") || input.contains('/') {
        match lower.find("/invite/") {
            Some(at) => input[at + "/invite/".len()..].trim_end_matches('/'),
            None => return Parsed::Incomplete(NOT_A_LINK),
        }
    } else {
        input
    };
    let mut out = String::with_capacity(CODE_LEN);
    for c in code.chars() {
        let c = match c.to_ascii_uppercase() {
            '-' | ' ' => continue,
            'I' | 'L' => '1',
            'O' => '0',
            c if c.is_ascii() && ALPHABET.contains(&(c as u8)) => c,
            c if c.is_ascii_alphanumeric() => return Parsed::Wrong(CODE_SHAPE),
            _ => return Parsed::Wrong(CODE_CHARACTERS),
        };
        out.push(c);
    }
    match out.len() {
        n if n < CODE_LEN => Parsed::Incomplete(CODE_SHAPE),
        CODE_LEN => Parsed::Code(out),
        _ => Parsed::Wrong(CODE_SHAPE),
    }
}

/// What someone with the link sees before signing in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvitePreview {
    /// Canonical.
    pub code: String,
    pub workspace_name: String,
    /// "team" or "community".
    pub workspace_kind: String,
    pub member_count: u32,
    /// Who made the invite (their display name).
    pub inviter: String,
    /// `None`: never.
    pub expires_at_ms: Option<i64>,
    /// Why it can't be used, if it can't.
    pub problem: Option<Problem>,
    /// The workspace's icon colour, 0 to `ICON_COLOURS` - 1 of the
    /// palette, as its overview carries it (`Workspace.icon_colour`);
    /// `None` (left out of the JSON): the default, or a server from
    /// before it. Its uploaded icon isn't here: only members may read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_colour: Option<u32>,
}

/// Why an invite can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    Expired,
    UsedUp,
    Revoked,
}

impl Problem {
    /// What the person reads; `inviter` is who to ask for a new one.
    #[must_use]
    pub fn message(self, inviter: &str) -> String {
        match self {
            Self::Expired => format!("This invite has expired. Ask {inviter} for a new one."),
            Self::UsedUp => format!(
                "This invite has been used as many times as it allows. Ask {inviter} for a new one."
            ),
            Self::Revoked => {
                format!("This invite no longer works. Ask {inviter} for a new one.")
            }
        }
    }
}

/// The body of a failed preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteError {
    pub code: InviteErrorCode,
    /// Safe to show.
    pub message: String,
    #[serde(default)]
    pub retry_after_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteErrorCode {
    /// 400: not a code.
    Invalid,
    /// 404: no such invite (or its workspace is gone).
    Unknown,
    /// 429: too many lookups from this address.
    RateLimited,
    /// 503
    Unavailable,
}

/// What an unknown code says.
pub const UNKNOWN: &str = "There's no invite with that code. Check it, or ask for a new link.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_url_is_its_path_under_the_base() {
        assert_eq!(
            preview_url("https://kizuna.example/", "ABCDEFGHJKMN"),
            "https://kizuna.example/v1/invites/ABCDEFGHJKMN"
        );
    }

    #[test]
    fn codes_are_twelve_unambiguous_characters() {
        let code = code_from([0xff; 8]);
        assert_eq!(code.len(), CODE_LEN);
        assert_eq!(code_from([0; 8]), "000000000000");
        assert!(code.chars().all(|c| ALPHABET.contains(&(c as u8))));
        assert_ne!(
            code_from([1, 2, 3, 4, 5, 6, 7, 8]),
            code_from([1, 2, 3, 4, 5, 6, 7, 9])
        );
        assert_eq!(display_code("ABCDEFGHJKMN"), "ABCD-EFGH-JKMN");
        assert_eq!(
            invite_link("https://kizuna-dev.bitbound.app/", "ABCDEFGHJKMN"),
            "https://kizuna-dev.bitbound.app/invite/ABCD-EFGH-JKMN"
        );
    }

    #[test]
    fn links_and_codes_parse_forgivingly() {
        let want = Parsed::Code("8XK2PQ7M4D9R".into());
        assert_eq!(parse("8XK2-PQ7M-4D9R"), want);
        assert_eq!(parse(" 8xk2pq7m4d9r "), want);
        assert_eq!(
            parse("https://chat.example.org/invite/8XK2-PQ7M-4D9R/"),
            want
        );
        // Look-alikes.
        assert_eq!(parse("IL0O-0000-0000"), Parsed::Code("110000000000".into()));
        assert_eq!(parse(""), Parsed::Incomplete(EMPTY));
        assert_eq!(parse("8XK2-PQ"), Parsed::Incomplete(CODE_SHAPE));
        assert_eq!(
            parse("https://example.org/x"),
            Parsed::Incomplete(NOT_A_LINK)
        );
        assert_eq!(parse("8XK2-PQ7M-4D9R-X"), Parsed::Wrong(CODE_SHAPE));
        assert_eq!(parse("8XK2_PQ7M"), Parsed::Wrong(CODE_CHARACTERS));
        assert_eq!(parse("UUUU"), Parsed::Wrong(CODE_SHAPE), "U isn't used");
    }

    #[test]
    fn choices_read_well() {
        let e: Vec<String> = EXPIRY_CHOICES.iter().map(|s| expiry_label(*s)).collect();
        assert_eq!(e, ["30 minutes", "1 hour", "1 day", "7 days", "Never"]);
        let m: Vec<String> = MAX_USES_CHOICES
            .iter()
            .map(|n| max_uses_label(*n))
            .collect();
        assert_eq!(
            m,
            [
                "No limit", "1 use", "5 uses", "10 uses", "25 uses", "100 uses"
            ]
        );
    }

    #[test]
    fn time_left_reads_in_words() {
        const MINUTE: i64 = 60_000;
        const HOUR: i64 = 60 * MINUTE;
        let now = 1_000_000_000;
        let left = |ms: i64| time_left(now + ms, now);
        assert_eq!(left(7 * 24 * HOUR - 5).as_deref(), Some("7 days"));
        assert_eq!(left(24 * HOUR - 5).as_deref(), Some("1 day"));
        assert_eq!(left(23 * HOUR + 45 * MINUTE).as_deref(), Some("1 day"));
        assert_eq!(left(23 * HOUR).as_deref(), Some("23 hours"));
        assert_eq!(left(60 * MINUTE - 5).as_deref(), Some("1 hour"));
        assert_eq!(left(20 * MINUTE - 1).as_deref(), Some("20 minutes"));
        assert_eq!(left(10).as_deref(), Some("1 minute"));
        assert_eq!(left(0), None);
        assert_eq!(left(-10), None);
    }

    #[test]
    fn the_preview_is_plain_json() {
        let p = InvitePreview {
            code: "8XK2PQ7M4D9R".into(),
            workspace_name: "Book club".into(),
            workspace_kind: "community".into(),
            member_count: 3,
            inviter: "Ada".into(),
            expires_at_ms: None,
            problem: Some(Problem::UsedUp),
            icon_colour: None,
        };
        let json = serde_json::to_string(&p).expect("json");
        assert!(json.contains("\"problem\":\"used_up\""), "{json}");
        assert_eq!(
            serde_json::from_str::<InvitePreview>(&json).expect("back"),
            p
        );
    }

    /// Without a colour the JSON is as it was before the field (the same
    /// bytes), and a preview from such a server reads as the default; with
    /// one, it says so and reads back.
    #[test]
    fn the_icon_colour_is_left_out_when_default() {
        let old = r#"{"code":"8XK2PQ7M4D9R","workspace_name":"Book club","workspace_kind":"community","member_count":3,"inviter":"Ada","expires_at_ms":null,"problem":null}"#;
        let p = InvitePreview {
            code: "8XK2PQ7M4D9R".into(),
            workspace_name: "Book club".into(),
            workspace_kind: "community".into(),
            member_count: 3,
            inviter: "Ada".into(),
            expires_at_ms: None,
            problem: None,
            icon_colour: None,
        };
        assert_eq!(serde_json::to_string(&p).expect("json"), old);
        assert_eq!(serde_json::from_str::<InvitePreview>(old).expect("old"), p);
        let coloured = InvitePreview {
            icon_colour: Some(5),
            ..p
        };
        let json = serde_json::to_string(&coloured).expect("json");
        assert!(json.ends_with(r#","icon_colour":5}"#), "{json}");
        assert_eq!(
            serde_json::from_str::<InvitePreview>(&json).expect("back"),
            coloured
        );
    }
}
