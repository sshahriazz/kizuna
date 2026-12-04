//! Rules forms and screens share: checked as people type, so the form says
//! what is wrong before the server does. Who people are (usernames,
//! passkeys, passwords) is the identity server's business (ZITADEL, ADR 027),
//! so no identity rules live here.

/// `"14:05"`: minutes and seconds left (slow mode, a timer).
#[must_use]
pub fn countdown(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdowns_read_as_minutes_and_seconds() {
        assert_eq!(countdown(15 * 60), "15:00");
        assert_eq!(countdown(65), "1:05");
        assert_eq!(countdown(0), "0:00");
    }
}
