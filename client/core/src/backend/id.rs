//! Typed ids (C8, ADR 038): [`Id<T>`], 16 bytes, shown as a UUID, typed
//! by what it names, so a channel's id can't be passed where a message's
//! is wanted.
//!
//! An id is made once, where it enters: from the wire's 16 bytes
//! ([`Id::from_wire`], in the live backend's wire mapping), from a UUID's
//! text ([`Id::parse`]: a sign-in's principal, a test), or by the mock,
//! which makes its own. Anything else is an [`IdError`], never an empty
//! id: there is no `Default`, so an id can't be made up by accident, and
//! one going out is always its 16 bytes. "No id" is an `Option`.
//!
//! Formatting and parsing are our own (no `uuid` crate): ids are only
//! read, compared and shown here, never generated from randomness.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::str::FromStr;

use super::{BackendError, Category, Channel, ChatMessage, DeviceSession, Workspace};

/// What a person's id names (a principal; ADR 027): someone as the server
/// knows them. Their profile is [`Profile`](super::Profile).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Person {}

/// What a role's id names (the access context's roles): a member holds
/// some, and a member list groups by them (slice 4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {}

/// A role's id.
pub type RoleId = Id<Role>;
/// A workspace's id.
pub type WorkspaceId = Id<Workspace>;
/// A channel's id.
pub type ChannelId = Id<Channel>;
/// A category's id.
pub type CategoryId = Id<Category>;
/// A message's id (a UUIDv7: an address, not the order).
pub type MessageId = Id<ChatMessage>;
/// A person's id (the author of a message, a workspace's owner).
pub type PersonId = Id<Person>;
/// One of the person's sign-ins ([`DeviceSession`]).
pub type DeviceSessionId = Id<DeviceSession>;

/// The id of a `T`: 16 bytes, shown as a UUID
/// (`0192e0a0-0000-7000-8000-00000000000f`). Ordered by its bytes, which
/// is the order of its text.
pub struct Id<T> {
    bytes: [u8; 16],
    of: PhantomData<fn() -> T>,
}

/// Why bytes or text aren't an id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdError {
    /// Not 16 bytes: how many there were (0: none, where one is needed).
    Length(usize),
    /// All zeros: the nil UUID names nothing.
    Nil,
    /// Text that isn't a UUID (32 hex digits, grouped 8-4-4-4-12 or not).
    Text,
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length(n) => write!(f, "an id is 16 bytes, not {n}"),
            Self::Nil => f.write_str("the nil UUID isn't an id"),
            Self::Text => f.write_str("not a UUID"),
        }
    }
}

impl std::error::Error for IdError {}

/// An answer carrying a bad id wasn't understood.
impl From<IdError> for BackendError {
    fn from(_: IdError) -> Self {
        Self::NotUnderstood
    }
}

impl<T> Id<T> {
    /// These 16 bytes, as they are: for ids this code makes itself (the
    /// mock's, fixtures). Unchecked: it takes the nil UUID too, so data
    /// from outside comes in through [`Id::from_wire`] or [`Id::parse`].
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self {
            bytes,
            of: PhantomData,
        }
    }

    /// This number's 16 bytes, most significant first, so
    /// `0x0192e0a0_0000_7000_8000_00000000000f` reads as it is shown. As
    /// [`Id::from_bytes`]: for code-made ids and fixtures, nil unchecked.
    #[must_use]
    pub const fn from_u128(n: u128) -> Self {
        Self::from_bytes(n.to_be_bytes())
    }

    /// An id from the wire, where ids are 16 bytes.
    ///
    /// # Errors
    /// Not 16 bytes, or all zeros.
    pub fn from_wire(bytes: &[u8]) -> Result<Self, IdError> {
        let bytes = <[u8; 16]>::try_from(bytes).map_err(|_| IdError::Length(bytes.len()))?;
        Self::checked(bytes)
    }

    /// An id the wire may leave out: none (empty) is `None`.
    ///
    /// # Errors
    /// Something other than nothing or 16 bytes, or all zeros.
    pub fn from_wire_optional(bytes: &[u8]) -> Result<Option<Self>, IdError> {
        if bytes.is_empty() {
            return Ok(None);
        }
        Self::from_wire(bytes).map(Some)
    }

    /// An id from a UUID's text, either case, with or without its hyphens
    /// (8-4-4-4-12).
    ///
    /// # Errors
    /// Anything else, or the nil UUID.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        let hyphens: &[usize] = match text.len() {
            32 => &[],
            36 => &[8, 13, 18, 23],
            _ => return Err(IdError::Text),
        };
        // 32 digits, two to a byte, written as they are read.
        let mut bytes = [0u8; 16];
        let mut digits = 0usize;
        for (at, b) in text.bytes().enumerate() {
            match (hyphens.contains(&at), b) {
                (true, b'-') => {}
                (false, _) => {
                    let byte = bytes.get_mut(digits / 2).ok_or(IdError::Text)?;
                    *byte = (*byte << 4) | nibble(b)?;
                    digits += 1;
                }
                (true, _) => return Err(IdError::Text),
            }
        }
        Self::checked(bytes)
    }

    /// Its 16 bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.bytes
    }

    /// Its 16 bytes as the wire carries them.
    #[must_use]
    pub fn to_wire(self) -> Vec<u8> {
        self.bytes.to_vec()
    }

    fn checked(bytes: [u8; 16]) -> Result<Self, IdError> {
        if bytes == [0; 16] {
            return Err(IdError::Nil);
        }
        Ok(Self::from_bytes(bytes))
    }
}

/// A hex digit's value.
fn nibble(digit: u8) -> Result<u8, IdError> {
    match digit {
        b'0'..=b'9' => Ok(digit - b'0'),
        b'a'..=b'f' => Ok(digit - b'a' + 10),
        b'A'..=b'F' => Ok(digit - b'A' + 10),
        _ => Err(IdError::Text),
    }
}

// By hand, not derived: a derive would ask the same of `T`, and the
// markers (`Channel`, `Person`, …) needn't be copyable or ordered.
impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.bytes == other.bytes
    }
}

impl<T> Eq for Id<T> {}

impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bytes.cmp(&other.bytes)
    }
}

impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bytes.hash(state);
    }
}

/// The UUID's text, lowercase and hyphenated.
impl<T> fmt::Display for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, b) in self.bytes.iter().enumerate() {
            if matches!(at, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{b:02x}")?;
        }
        Ok(())
    }
}

impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({self})")
    }
}

impl<T> FromStr for Id<T> {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        Self::parse(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "0192e0a0-0000-7000-8000-00000000000f";

    #[test]
    fn text_and_bytes_go_both_ways() {
        let id = ChannelId::parse(TEXT).unwrap();
        assert_eq!(id.to_string(), TEXT);
        assert_eq!(format!("{id:?}"), format!("Id({TEXT})"));
        assert_eq!(
            id,
            ChannelId::from_u128(0x0192e0a0_0000_7000_8000_00000000000f)
        );
        assert_eq!(ChannelId::from_wire(&id.to_wire()), Ok(id));
        assert_eq!(id.as_bytes()[15], 0x0f);
        // Upper case and without hyphens: the same id, shown the usual way.
        let loud = TEXT.to_uppercase().replace('-', "");
        assert_eq!(loud.parse::<ChannelId>(), Ok(id));
    }

    #[test]
    fn bad_ids_are_errors_never_empty_ids() {
        for bad in [
            "",
            "nope",
            "zz92e0a0-0000-7000-8000-00000000000f",
            "0192e0a0-0000-7000-8000-00000000000",
            "0192e0a0-0000-7000-8000-00000000000f0",
            "0192e0a000-00-7000-8000-00000000000f",
            "0192e0a0+0000-7000-8000-00000000000f",
            "+192e0a000007000800000000000000f",
            "0192e0a0-0000-7000-8000-00000000000é",
        ] {
            assert_eq!(MessageId::parse(bad), Err(IdError::Text), "{bad:?}");
        }
        assert_eq!(
            MessageId::parse("00000000-0000-0000-0000-000000000000"),
            Err(IdError::Nil)
        );
        assert_eq!(MessageId::from_wire(&[]), Err(IdError::Length(0)));
        assert_eq!(MessageId::from_wire(&[7; 15]), Err(IdError::Length(15)));
        assert_eq!(MessageId::from_wire(&[7; 17]), Err(IdError::Length(17)));
        assert_eq!(MessageId::from_wire(&[0; 16]), Err(IdError::Nil));
        assert_eq!(MessageId::from_wire_optional(&[]), Ok(None));
        assert_eq!(
            MessageId::from_wire_optional(&[7; 16]),
            Ok(Some(MessageId::from_bytes([7; 16])))
        );
        assert_eq!(
            MessageId::from_wire_optional(&[7; 3]),
            Err(IdError::Length(3))
        );
        assert_eq!(
            BackendError::from(IdError::Nil),
            BackendError::NotUnderstood
        );
        assert_eq!(IdError::Length(3).to_string(), "an id is 16 bytes, not 3");
    }

    #[test]
    fn ids_order_as_their_text_does() {
        let mut ids: Vec<PersonId> = [0x20u128, 0x1_0000, 0x3, 0xff]
            .into_iter()
            .map(PersonId::from_u128)
            .collect();
        ids.sort();
        let texts: Vec<String> = ids.iter().map(ToString::to_string).collect();
        let mut sorted = texts.clone();
        sorted.sort();
        assert_eq!(texts, sorted);
    }
}
