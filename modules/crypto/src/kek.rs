//! The key-encryption key (KEK) as a port: it wraps new data keys and
//! unwraps stored ones, and never leaves wherever it lives. The server's is
//! OpenBao Transit ([`crate::Transit`]); tests use
//! `testing::FakeKek` (the `testing` feature).

use futures_util::future::BoxFuture;
use zeroize::Zeroizing;

/// The KEK couldn't do it (unreachable, refused, or a reply that doesn't
/// read); details for the log, never key material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KekError(pub String);

impl std::fmt::Display for KekError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for KekError {}

/// A data key as the KEK wrapped it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrapped {
    /// What the KEK returned (Transit: `vault:v<N>:<base64>`), stored as is.
    pub ciphertext: Vec<u8>,
    /// The KEK version that wrapped it ([`version_of`]).
    pub version: i32,
}

/// One unwrapped data key: wiped from memory when dropped.
pub type Plain = Zeroizing<Vec<u8>>;

/// Wraps and unwraps data keys.
pub trait Kek: Send + Sync + 'static {
    /// The KEK's name (`crypto.data_keys.kek_name`).
    fn name(&self) -> &str;

    /// Wraps the new data key `dek`.
    fn wrap<'a>(&'a self, dek: &'a [u8]) -> BoxFuture<'a, Result<Wrapped, KekError>>;

    /// Unwraps every one of `wrapped` in one call, in order; `None` for one
    /// that didn't unwrap (the rest still do).
    fn unwrap<'a>(
        &'a self,
        wrapped: &'a [Vec<u8>],
    ) -> BoxFuture<'a, Result<Vec<Option<Plain>>, KekError>>;
}

/// The key version in a Transit ciphertext (`vault:v3:…` → 3).
#[must_use]
pub fn version_of(ciphertext: &[u8]) -> Option<i32> {
    let rest = ciphertext.strip_prefix(b"vault:v")?;
    let end = rest.iter().position(|b| *b == b':')?;
    std::str::from_utf8(&rest[..end]).ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_comes_from_the_prefix() {
        assert_eq!(version_of(b"vault:v1:abc="), Some(1));
        assert_eq!(version_of(b"vault:v12:abc="), Some(12));
        assert_eq!(version_of(b"vault:vx:abc="), None);
        assert_eq!(version_of(b"vault:v3"), None);
        assert_eq!(version_of(b"v1:abc"), None);
    }
}
