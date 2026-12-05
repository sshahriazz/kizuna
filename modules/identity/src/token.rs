//! Kizuna's session tokens: `kzs_` and 32 random bytes (base64url). Only
//! their SHA-256 is stored, so a database leak gives no usable session.

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::{SecureRandom as _, SystemRandom};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// Every session token starts with this, so a leaked one is easy to spot
/// (secret scanners, logs).
pub const PREFIX: &str = "kzs_";
const RANDOM_BYTES: usize = 32;
/// `kzs_` + 43 base64url characters.
pub const LEN: usize = PREFIX.len() + 43;

/// A new token and its hash. Err: the system's random source failed.
pub fn issue() -> Result<(String, [u8; 32]), aws_lc_rs::error::Unspecified> {
    let mut bytes = [0_u8; RANDOM_BYTES];
    SystemRandom::new().fill(&mut bytes)?;
    let token = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes));
    let hash = hash(&token);
    Ok((token, hash))
}

/// The stored form of `token`.
#[must_use]
pub fn hash(token: &str) -> [u8; 32] {
    let mut out = [0_u8; 32];
    out.copy_from_slice(digest(&SHA256, token.as_bytes()).as_ref());
    out
}

/// Whether `token` could be one of ours (cheap, before any lookup).
#[must_use]
pub fn well_formed(token: &str) -> bool {
    token.len() == LEN
        && token.starts_with(PREFIX)
        && token[PREFIX.len()..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_unique_prefixed_and_hash_stably() {
        let (a, ha) = issue().expect("random");
        let (b, hb) = issue().expect("random");
        assert_ne!(a, b);
        assert_ne!(ha, hb);
        assert!(well_formed(&a) && well_formed(&b), "{a}");
        assert_eq!(hash(&a), ha);
    }

    #[test]
    fn malformed_tokens_are_refused_before_lookup() {
        assert!(!well_formed(""));
        assert!(!well_formed("kzs_short"));
        assert!(!well_formed(&format!("xyz_{}", "a".repeat(43))));
        assert!(!well_formed(&format!("kzs_{}", "a/".repeat(21) + "a")));
        assert!(well_formed(&format!("kzs_{}", "a".repeat(43))));
    }
}
