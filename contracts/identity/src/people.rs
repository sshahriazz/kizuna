//! People search (slice 4.7): the protobuf payloads of
//! `identity.search_people`, from `proto/kizuna/identity/v1/people.proto`,
//! and what a query must be ([`query`]).

pub use super::generated::{People, PersonFound, SearchPeople};
pub use prost::Message;

/// `Command.type`: [`SearchPeople`] → [`People`].
pub const SEARCH_PEOPLE: &str = "identity.search_people";
/// [`People`] as the reply's `Any`.
pub const PEOPLE_TYPE: &str = "type.googleapis.com/kizuna.identity.v1.People";
/// The shortest query, in characters.
pub const PEOPLE_QUERY_MIN: usize = 2;
/// The longest query, in characters.
pub const PEOPLE_QUERY_MAX: usize = 64;
/// The most people one search returns.
pub const PEOPLE_MAX: u32 = 20;
/// People returned when the limit is 0.
pub const PEOPLE_DEFAULT: u32 = 10;
/// A query shorter than [`PEOPLE_QUERY_MIN`] or longer than
/// [`PEOPLE_QUERY_MAX`].
pub const BAD_QUERY: &str = "Type 2 to 64 characters of a name or @username.";

/// The query as searched: trimmed, without a leading `@`.
///
/// # Errors
/// [`BAD_QUERY`] when it is too short or too long.
pub fn query(raw: &str) -> Result<&str, &'static str> {
    let q = raw.trim();
    let q = q.strip_prefix('@').unwrap_or(q).trim();
    let n = q.chars().count();
    if (PEOPLE_QUERY_MIN..=PEOPLE_QUERY_MAX).contains(&n) {
        Ok(q)
    } else {
        Err(BAD_QUERY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_are_trimmed_and_bounded() {
        assert_eq!(query("  @mei "), Ok("mei"));
        assert_eq!(query("Mei Chen"), Ok("Mei Chen"));
        assert_eq!(query("@m"), Err(BAD_QUERY));
        assert_eq!(query(" é "), Err(BAD_QUERY));
        assert_eq!(query("éé"), Ok("éé"));
        assert!(query(&"x".repeat(PEOPLE_QUERY_MAX)).is_ok());
        assert_eq!(query(&"x".repeat(PEOPLE_QUERY_MAX + 1)), Err(BAD_QUERY));
    }
}
