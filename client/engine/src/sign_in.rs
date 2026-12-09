//! Signing in's secrets and checks (slice 3.1, ADR 027; plan C0.3): PKCE
//! (RFC 7636, S256), the `state` that ties the browser's answer to this
//! sign-in, and the ID token's `nonce`. The flow's I/O (the identity
//! server's discovery, the loopback port, the token and exchange calls)
//! is the host's (`kizuna_client_host_native::sign_in` on the desktop);
//! the authorization link and the query codec are
//! `kizuna_client_core::sign_in`.
//!
//! # Where the randomness comes from (the PKCE decision, C14)
//!
//! **From the host.** [`SignInSecrets::from_entropy`] takes
//! [`ENTROPY_LEN`] bytes the host drew from its own secure source: the OS
//! (`getrandom`) on the desktop, `crypto.getRandomValues` in a browser,
//! `Random.secure()` in Dart. This crate draws none, because:
//!
//! - **The portable rules.** No portable crate reads the outside world
//!   (clock, sockets, keychain); a randomness source is the same kind of
//!   input, and comes in the way time does (as `now`).
//! - **wasm32 stays plain.** `getrandom` on `wasm32-unknown-unknown` needs
//!   its `wasm_js` backend, which pulls `wasm-bindgen` into every build and
//!   is known to break non-web wasm hosts; Flutter's own hosts differ
//!   again. A host-supplied buffer works on all of them unchanged.
//! - **Tests are exact.** Fixed bytes give fixed secrets (the RFC's test
//!   vector below), as the fake clock gives fixed times.
//!
//! The hashing is pure Rust (`sha2`, RustCrypto), which builds for wasm32
//! with no C toolchain; `ring`, which the desktop flow used before, does
//! not build there without one.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use sha2::{Digest as _, Sha256};

/// Random bytes per secret: 32, so each is 43 base64url characters
/// (RFC 7636 §4.1 asks for a verifier of 43 to 128).
pub const SECRET_BYTES: usize = 32;

/// How many random bytes [`SignInSecrets::from_entropy`] takes: one
/// [`SECRET_BYTES`] each for the verifier, the state and the nonce.
pub const ENTROPY_LEN: usize = 3 * SECRET_BYTES;

/// The host's random bytes for one sign-in.
pub type Entropy = [u8; ENTROPY_LEN];

/// One sign-in's secrets: the PKCE verifier (sent only to the identity
/// server's token endpoint), the `state` the browser brings back, and the
/// `nonce` the ID token must carry. Their `Debug` hides them.
#[derive(Clone, PartialEq, Eq)]
pub struct SignInSecrets {
    verifier: String,
    state: String,
    nonce: String,
}

impl fmt::Debug for SignInSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SignInSecrets(<secret>)")
    }
}

impl SignInSecrets {
    /// The secrets made from `entropy` (the host's secure random bytes;
    /// never reuse them).
    #[must_use]
    pub fn from_entropy(entropy: &Entropy) -> Self {
        let mut parts = entropy
            .as_chunks::<SECRET_BYTES>()
            .0
            .iter()
            .map(|part| URL_SAFE_NO_PAD.encode(part));
        // ENTROPY_LEN is exactly three parts.
        let mut next = || parts.next().unwrap_or_default();
        Self {
            verifier: next(),
            state: next(),
            nonce: next(),
        }
    }

    /// The PKCE verifier (for the token request only).
    #[must_use]
    pub fn verifier(&self) -> &str {
        &self.verifier
    }

    /// The `state` for the authorization link.
    #[must_use]
    pub fn state(&self) -> &str {
        &self.state
    }

    /// The `nonce` for the authorization link.
    #[must_use]
    pub fn nonce(&self) -> &str {
        &self.nonce
    }

    /// The PKCE challenge for the authorization link (S256).
    #[must_use]
    pub fn challenge(&self) -> String {
        challenge(&self.verifier)
    }

    /// The browser's answer is for this sign-in (an old tab's is not).
    #[must_use]
    pub fn state_matches(&self, state: Option<&str>) -> bool {
        state == Some(self.state.as_str())
    }

    /// `id_token` was issued for this sign-in (its `nonce` claim).
    #[must_use]
    pub fn nonce_matches(&self, id_token: &str) -> bool {
        nonce_matches(id_token, &self.nonce)
    }
}

/// PKCE S256: base64url(SHA-256(`verifier`)), unpadded.
#[must_use]
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Whether `id_token`'s `nonce` claim is `nonce`. The token came straight
/// from the identity server over TLS (OIDC Core §3.1.3.7: its signature is
/// for Kizuna's server to check, and it does); a token that isn't a JWT,
/// or has no nonce, doesn't match.
#[must_use]
pub fn nonce_matches(id_token: &str, nonce: &str) -> bool {
    #[derive(Deserialize)]
    struct Claims {
        nonce: Option<String>,
    }
    id_token
        .split('.')
        .nth(1)
        .and_then(|payload| URL_SAFE_NO_PAD.decode(payload).ok())
        .and_then(|json| serde_json::from_slice::<Claims>(&json).ok())
        .and_then(|claims| claims.nonce)
        .is_some_and(|n| n == nonce)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(claims: &str) -> String {
        format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims))
    }

    #[test]
    fn the_challenge_is_rfc_7636_s() {
        // RFC 7636, Appendix B.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn the_same_bytes_give_the_same_secrets_and_each_part_differs() {
        let mut entropy = [0_u8; ENTROPY_LEN];
        for (i, b) in entropy.iter_mut().enumerate() {
            *b = u8::try_from(i).unwrap();
        }
        let s = SignInSecrets::from_entropy(&entropy);
        assert_eq!(s, SignInSecrets::from_entropy(&entropy));
        assert_eq!(s.verifier().len(), 43, "RFC 7636: 43 to 128");
        assert_ne!(s.verifier(), s.state());
        assert_ne!(s.state(), s.nonce());
        assert_eq!(s.challenge(), challenge(s.verifier()));
        assert!(s.state_matches(Some(s.state())));
        assert!(!s.state_matches(Some("old")) && !s.state_matches(None));
        assert_eq!(format!("{s:?}"), "SignInSecrets(<secret>)", "hidden");
    }

    #[test]
    fn only_a_token_with_this_nonce_matches() {
        let s = SignInSecrets::from_entropy(&[7; ENTROPY_LEN]);
        let ours = token(&format!(r#"{{"sub":"1","nonce":"{}"}}"#, s.nonce()));
        assert!(s.nonce_matches(&ours));
        assert!(!s.nonce_matches(&token(r#"{"sub":"1","nonce":"else"}"#)));
        assert!(!s.nonce_matches(&token(r#"{"sub":"1"}"#)), "no nonce");
        assert!(!s.nonce_matches("not-a-jwt"));
        assert!(!s.nonce_matches("a.!!!.c"), "not base64url");
    }
}
