//! The identity rules a person sees while signing up (software design §2):
//! checked as they type, so the form says what is wrong before the server
//! does. The server checks the same rules again (Phase 3).

/// Usernames: 3–32 of `a–z`, `0–9`, `_` and `.`.
pub const USERNAME_MIN: usize = 3;
pub const USERNAME_MAX: usize = 32;
/// PINs: 6–8 digits.
pub const PIN_MIN: usize = 6;
pub const PIN_MAX: usize = 8;
/// Wrong PINs in a row before the account locks.
pub const MAX_ATTEMPTS: u32 = 5;
/// How long a locked account stays locked.
pub const LOCKOUT_SECS: u64 = 15 * 60;

/// What is wrong with `name` as a username, in words; `None` if it's fine.
#[must_use]
pub fn username_problem(name: &str) -> Option<&'static str> {
    let len = name.chars().count();
    if len < USERNAME_MIN {
        Some("Use at least 3 characters.")
    } else if len > USERNAME_MAX {
        Some("Use at most 32 characters.")
    } else if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
    {
        Some("Use only lowercase letters, digits, dots and underscores.")
    } else {
        None
    }
}

/// One PIN rule and whether `pin` meets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinRule {
    pub label: &'static str,
    pub met: bool,
}

/// The PIN rules, in the order the form lists them.
#[must_use]
pub fn pin_rules(pin: &str) -> [PinRule; 3] {
    let digits: Vec<u32> = pin.chars().filter_map(|c| c.to_digit(10)).collect();
    let all_digits = digits.len() == pin.chars().count();
    let length = all_digits && (PIN_MIN..=PIN_MAX).contains(&digits.len());
    let repeated = digits.windows(2).all(|w| w[0] == w[1]);
    let rising = digits.windows(2).all(|w| w[1] == w[0] + 1);
    let falling = digits.windows(2).all(|w| w[0] == w[1] + 1);
    [
        PinRule {
            label: "6 to 8 digits",
            met: length,
        },
        PinRule {
            label: "Not all the same digit",
            met: !digits.is_empty() && !repeated,
        },
        PinRule {
            label: "Not a sequence like 123456",
            met: digits.len() > 1 && !rising && !falling,
        },
    ]
}

/// Whether `pin` meets every rule.
#[must_use]
pub fn pin_ok(pin: &str) -> bool {
    pin_rules(pin).iter().all(|r| r.met)
}

/// `"14:05"`: minutes and seconds left of a lockout.
#[must_use]
pub fn countdown(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_follow_the_pattern() {
        assert_eq!(username_problem("mei.chen_2"), None);
        assert!(username_problem("ab").is_some());
        assert!(username_problem(&"a".repeat(33)).is_some());
        assert_eq!(username_problem(&"a".repeat(32)), None);
        assert!(username_problem("Mei").is_some(), "lowercase only");
        assert!(username_problem("mei chen").is_some());
        assert!(username_problem("mei-chen").is_some());
    }

    #[test]
    fn pins_are_six_to_eight_digits_neither_repeated_nor_a_sequence() {
        let met = |pin: &str| pin_rules(pin).map(|r| r.met);
        assert!(pin_ok("402917"));
        assert!(pin_ok("40291735"));
        assert_eq!(met("40291"), [false, true, true], "too short");
        assert_eq!(met("402917351"), [false, true, true], "too long");
        assert_eq!(met("40a917"), [false, true, true], "digits only");
        assert_eq!(met("111111"), [true, false, true]);
        assert_eq!(met("123456"), [true, true, false]);
        assert_eq!(met("876543"), [true, true, false], "falling too");
        assert_eq!(
            met("123457"),
            [true, true, true],
            "almost a sequence is fine"
        );
        assert_eq!(met(""), [false, false, false]);
    }

    #[test]
    fn countdowns_read_as_minutes_and_seconds() {
        assert_eq!(countdown(LOCKOUT_SECS), "15:00");
        assert_eq!(countdown(65), "1:05");
        assert_eq!(countdown(0), "0:00");
    }
}
