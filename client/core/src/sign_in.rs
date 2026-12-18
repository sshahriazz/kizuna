//! Signing in (slice 3.1, ADR 027): what any app needs, with no I/O. The
//! app is a public OIDC client; the flow with its HTTP calls, loopback
//! port, PKCE hashing and randomness is `kizuna_client_host_native::sign_in`.
//!
//! Here: the errors and outcomes ([`SignInError`], [`ApiFailure`], [`Flow`]),
//! where people sign in ([`host_of`]), the authorization link
//! ([`authorization_url`], PKCE S256 with a `state` and a `nonce`) and the
//! query-string codec it and the loopback callback use.

use std::fmt::Display;
use std::time::Duration;

/// The contract's shapes, for the app (no direct contract dependency).
pub use kizuna_contract_identity::{ErrorCode, Principal, SignedIn, USERNAME_LEN, check_username};

/// How long the browser has to come back (the onboarding screen says "within
/// 10 minutes").
pub const BROWSER_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// The path the browser comes back to (registered as `http://127.0.0.1/callback`).
pub const CALLBACK_PATH: &str = "/callback";

/// Which page the browser opens: the same flow either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    SignIn,
    /// Open sign-up (`prompt=create`), then signed in.
    CreateAccount,
}

/// Why signing in didn't work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInError {
    /// The person cancelled in the browser, or here.
    Cancelled,
    /// The server or the identity server didn't answer (details for logs).
    Unreachable(String),
    /// The browser didn't come back in time.
    Expired,
    /// The account is turned off.
    Disabled,
    /// The identity server or Kizuna's server said no (details for logs).
    Refused(String),
}

impl std::fmt::Display for SignInError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "cancelled"),
            Self::Unreachable(why) => write!(f, "unreachable: {why}"),
            Self::Expired => write!(f, "expired"),
            Self::Disabled => write!(f, "account disabled"),
            Self::Refused(why) => write!(f, "refused: {why}"),
        }
    }
}

/// The host people see for `issuer` ("idm-dev.bitbound.app").
#[must_use]
pub fn host_of(issuer: &str) -> String {
    let rest = issuer.split_once("://").map_or(issuer, |(_, rest)| rest);
    rest.split(['/', '?', '#'])
        .next()
        .unwrap_or(rest)
        .to_owned()
}

/// A failed call to Kizuna's server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiFailure {
    /// `None`: it didn't answer (or not in the contract's shape).
    pub code: Option<ErrorCode>,
    /// Safe to show.
    pub message: String,
}

impl ApiFailure {
    /// The server didn't answer (`why` for the message).
    #[must_use]
    pub fn unreachable(why: impl Display) -> Self {
        Self {
            code: None,
            message: format!("Couldn't reach the server ({why})."),
        }
    }
}

/// What the authorization link asks the identity server for.
#[derive(Debug, Clone, Copy)]
pub struct AuthorizationRequest<'a> {
    /// The discovery document's `authorization_endpoint`.
    pub endpoint: &'a str,
    pub client_id: &'a str,
    /// The loopback address the browser comes back to.
    pub redirect_uri: &'a str,
    pub scopes: &'a [String],
    pub state: &'a str,
    pub nonce: &'a str,
    /// PKCE S256: base64url(SHA-256(verifier)).
    pub code_challenge: &'a str,
    pub flow: Flow,
}

/// The link to open in the browser: the authorization code flow with PKCE
/// (S256), and `prompt=create` to make an account.
#[must_use]
pub fn authorization_url(r: &AuthorizationRequest<'_>) -> String {
    let mut query = vec![
        ("client_id", r.client_id.to_owned()),
        ("redirect_uri", r.redirect_uri.to_owned()),
        ("response_type", "code".to_owned()),
        ("scope", r.scopes.join(" ")),
        ("state", r.state.to_owned()),
        ("nonce", r.nonce.to_owned()),
        ("code_challenge", r.code_challenge.to_owned()),
        ("code_challenge_method", "S256".to_owned()),
    ];
    if r.flow == Flow::CreateAccount {
        query.push(("prompt", "create".to_owned()));
    }
    let separator = if r.endpoint.contains('?') { '&' } else { '?' };
    format!("{}{separator}{}", r.endpoint, encode_query(&query))
}

// ── Query strings ────────────────────────────────────────────────────────

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `pairs` as a query string, every key and value percent-encoded.
#[must_use]
pub fn encode_query(pairs: &[(&str, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        let escaped = (byte == b'%')
            .then(|| {
                Some((
                    hex_digit(*bytes.get(i + 1)?)?,
                    hex_digit(*bytes.get(i + 2)?)?,
                ))
            })
            .flatten();
        match (byte, escaped) {
            (_, Some((hi, lo))) => {
                out.push(hi << 4 | lo);
                i += 3;
            }
            (b'+', None) => {
                out.push(b' ');
                i += 1;
            }
            (b, None) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A query string's pairs, decoded, in order (a key without `=` has an
/// empty value).
#[must_use]
pub fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (decode(k), decode(v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_strings_round_trip() {
        let pairs = [
            ("redirect_uri", "http://127.0.0.1:5/callback".to_owned()),
            ("scope", "openid profile".to_owned()),
        ];
        let query = encode_query(&pairs);
        assert_eq!(
            query,
            "redirect_uri=http%3A%2F%2F127.0.0.1%3A5%2Fcallback&scope=openid%20profile"
        );
        let back = parse_query(&query);
        assert_eq!(back[1], ("scope".to_owned(), "openid profile".to_owned()));
        assert_eq!(decode("a+b%2"), "a b%2", "a broken escape stays as it is");
        assert_eq!(decode("%E2%9C%93%"), "✓%");
        assert_eq!(
            host_of("https://idm-dev.bitbound.app/path"),
            "idm-dev.bitbound.app"
        );
    }

    #[test]
    fn the_host_is_what_people_recognise() {
        assert_eq!(host_of("https://idm.example"), "idm.example");
        assert_eq!(host_of("https://idm.example/oauth?x=1"), "idm.example");
        assert_eq!(host_of("http://idm.example:8080#top"), "idm.example:8080");
        assert_eq!(host_of("idm.example/path"), "idm.example");
    }

    #[test]
    fn errors_read_as_logs_want_them() {
        assert_eq!(SignInError::Cancelled.to_string(), "cancelled");
        assert_eq!(
            SignInError::Unreachable("no route".into()).to_string(),
            "unreachable: no route"
        );
        assert_eq!(SignInError::Expired.to_string(), "expired");
        assert_eq!(SignInError::Disabled.to_string(), "account disabled");
        assert_eq!(
            SignInError::Refused("nonce".into()).to_string(),
            "refused: nonce"
        );
        assert_eq!(
            ApiFailure::unreachable("HTTP 502"),
            ApiFailure {
                code: None,
                message: "Couldn't reach the server (HTTP 502).".into()
            }
        );
    }

    fn request(endpoint: &str, flow: Flow) -> String {
        let scopes = ["openid".to_owned(), "profile".to_owned()];
        authorization_url(&AuthorizationRequest {
            endpoint,
            client_id: "desktop",
            redirect_uri: "http://127.0.0.1:5/callback",
            scopes: &scopes,
            state: "s",
            nonce: "n",
            code_challenge: "c",
            flow,
        })
    }

    #[test]
    fn the_authorization_link_asks_for_the_code_with_pkce() {
        assert_eq!(
            request("https://idm.example/authorize", Flow::SignIn),
            "https://idm.example/authorize?client_id=desktop\
             &redirect_uri=http%3A%2F%2F127.0.0.1%3A5%2Fcallback&response_type=code\
             &scope=openid%20profile&state=s&nonce=n&code_challenge=c\
             &code_challenge_method=S256"
        );
        // Making an account opens sign-up; an endpoint with a query keeps it.
        let url = request(
            "https://idm.example/authorize?tenant=1",
            Flow::CreateAccount,
        );
        assert!(
            url.starts_with("https://idm.example/authorize?tenant=1&client_id=desktop&"),
            "{url}"
        );
        assert!(
            url.ends_with("&code_challenge_method=S256&prompt=create"),
            "{url}"
        );
        let params = parse_query(url.split_once('?').unwrap().1);
        assert_eq!(params.iter().filter(|(k, _)| k == "prompt").count(), 1);
    }
}
