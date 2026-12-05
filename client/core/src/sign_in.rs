//! Signing in (slice 3.1, ADR 027): the app is a public OIDC client.
//!
//! 1. [`start`]: asks the server where to sign in (`SignInConfig`), reads
//!    the identity server's discovery document, listens on a loopback port
//!    (`127.0.0.1`, any free port; RFC 8252 §7.3) and builds the authorization
//!    link with PKCE (S256), a `state` and a `nonce`.
//! 2. The app opens [`Pending::url`] in the system browser, where the person
//!    signs in (or creates an account, `prompt=create`). Kizuna never sees
//!    a password.
//! 3. [`Pending::finish`] (blocking; run it off the UI thread) waits for the
//!    browser to come back to the loopback port, shows a short Kizuna page
//!    there, trades the code for an ID token at the identity server, checks
//!    its nonce, and trades that at Kizuna's server for a session of ours.
//!
//! Only Kizuna's session token is kept (in the keychain, [`crate::vault`]);
//! the identity server's tokens are dropped once exchanged.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kizuna_contract_identity::{
    ApiError, ConfirmUsername, DeviceInfo, EXCHANGE_PATH, ExchangeRequest, ME_PATH,
    SIGN_IN_CONFIG_PATH, SIGN_OUT_PATH, SignInConfig, USERNAME_PATH,
};
use serde::Deserialize;

/// The contract's shapes, for the app (no direct contract dependency).
pub use kizuna_contract_identity::{ErrorCode, Principal, SignedIn, check_username};

/// How long the browser has to come back (the onboarding screen says "within
/// 10 minutes").
pub const BROWSER_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Each call to a server.
const CALL_TIMEOUT: Duration = Duration::from_secs(15);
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

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
}

/// A sign-in waiting for the browser.
pub struct Pending {
    base_url: String,
    listener: TcpListener,
    url: String,
    identity_host: String,
    redirect_uri: String,
    client_id: String,
    token_endpoint: String,
    verifier: String,
    state: String,
    nonce: String,
}

impl std::fmt::Debug for Pending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pending")
            .field("identity_host", &self.identity_host)
            .field("redirect_uri", &self.redirect_uri)
            .finish_non_exhaustive()
    }
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(CALL_TIMEOUT))
        .http_status_as_error(false)
        .user_agent(concat!("kizuna-desktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn random_token() -> Result<String, SignInError> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|e| SignInError::Unreachable(format!("no randomness ({e})")))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// PKCE S256: base64url(SHA-256(verifier)).
#[must_use]
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(ring::digest::digest(
        &ring::digest::SHA256,
        verifier.as_bytes(),
    ))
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

fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T, SignInError> {
    let mut response = agent()
        .get(url)
        .call()
        .map_err(|e| SignInError::Unreachable(format!("GET {url}: {e}")))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(SignInError::Unreachable(format!(
            "GET {url}: HTTP {status}"
        )));
    }
    response
        .body_mut()
        .read_json()
        .map_err(|e| SignInError::Unreachable(format!("GET {url}: {e}")))
}

/// Where the server's people sign in.
///
/// # Errors
/// The server doesn't answer, or answers something else.
pub fn sign_in_config(base_url: &str) -> Result<SignInConfig, SignInError> {
    get_json(&format!(
        "{}{SIGN_IN_CONFIG_PATH}",
        base_url.trim_end_matches('/')
    ))
}

/// Starts signing in to the server at `base_url`.
///
/// # Errors
/// The server or its identity server can't be reached, or no loopback port
/// is free.
pub fn start(base_url: &str, flow: Flow) -> Result<Pending, SignInError> {
    let config = sign_in_config(base_url)?;
    let issuer = config.issuer.trim_end_matches('/');
    let discovery: Discovery = get_json(&format!("{issuer}/.well-known/openid-configuration"))?;
    if discovery.issuer.trim_end_matches('/') != issuer {
        return Err(SignInError::Refused(format!(
            "the identity server calls itself {}, not {issuer}",
            discovery.issuer
        )));
    }
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| SignInError::Unreachable(format!("no loopback port ({e})")))?;
    let port = listener
        .local_addr()
        .map_err(|e| SignInError::Unreachable(format!("no loopback port ({e})")))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}{CALLBACK_PATH}");
    let (verifier, state, nonce) = (random_token()?, random_token()?, random_token()?);
    let mut query = vec![
        ("client_id", config.client_id.clone()),
        ("redirect_uri", redirect_uri.clone()),
        ("response_type", "code".to_owned()),
        ("scope", config.scopes.join(" ")),
        ("state", state.clone()),
        ("nonce", nonce.clone()),
        ("code_challenge", challenge(&verifier)),
        ("code_challenge_method", "S256".to_owned()),
    ];
    if flow == Flow::CreateAccount {
        query.push(("prompt", "create".to_owned()));
    }
    let separator = if discovery.authorization_endpoint.contains('?') {
        '&'
    } else {
        '?'
    };
    let url = format!(
        "{}{separator}{}",
        discovery.authorization_endpoint,
        encode_query(&query)
    );
    Ok(Pending {
        base_url: base_url.trim_end_matches('/').to_owned(),
        listener,
        url,
        identity_host: host_of(issuer),
        redirect_uri,
        client_id: config.client_id,
        token_endpoint: discovery.token_endpoint,
        verifier,
        state,
        nonce,
    })
}

/// What the browser brought back.
#[derive(Debug, PartialEq, Eq)]
enum Callback {
    Code(String),
    Error { error: String, description: String },
}

impl Pending {
    /// The link to open in the browser (also for "Copy link").
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Where people sign in, as they'd recognise it.
    #[must_use]
    pub fn identity_host(&self) -> &str {
        &self.identity_host
    }

    /// Waits for the browser (until `cancel` is set or [`BROWSER_TIMEOUT`]),
    /// then finishes signing in from `device`. Blocking.
    ///
    /// # Errors
    /// See [`SignInError`].
    pub fn finish(self, cancel: &AtomicBool, device: DeviceInfo) -> Result<SignedIn, SignInError> {
        let callback = self.wait_for_browser(cancel, Instant::now() + BROWSER_TIMEOUT)?;
        let code = match callback {
            Callback::Code(code) => code,
            // The person said no at the identity server.
            Callback::Error { error, .. } if error == "access_denied" => {
                return Err(SignInError::Cancelled);
            }
            Callback::Error { error, description } => {
                return Err(SignInError::Refused(format!("{error}: {description}")));
            }
        };
        let id_token = self.redeem(&code)?;
        if !nonce_matches(&id_token, &self.nonce) {
            return Err(SignInError::Refused(
                "the ID token's nonce doesn't match".to_owned(),
            ));
        }
        exchange(&self.base_url, &id_token, device)
    }

    fn wait_for_browser(
        &self,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<Callback, SignInError> {
        self.listener
            .set_nonblocking(true)
            .map_err(|e| SignInError::Unreachable(format!("loopback ({e})")))?;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(SignInError::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(SignInError::Expired);
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(callback) = self.answer(stream) {
                        return Ok(callback);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(SignInError::Unreachable(format!("loopback ({e})"))),
            }
        }
    }

    /// Reads one request; answers it. `Some` when it was the callback for
    /// this sign-in (anything else, like a favicon, gets 404).
    fn answer(&self, mut stream: TcpStream) -> Option<Callback> {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut line = String::new();
        let mut reader = BufReader::new(std::io::Read::take(&stream, 8 * 1024));
        if reader.read_line(&mut line).is_err() {
            return None;
        }
        // The rest of the headers: read and drop.
        let mut header = String::new();
        while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
            header.clear();
        }
        let target = line.split_whitespace().nth(1).unwrap_or_default();
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        if !line.starts_with("GET ") || path != CALLBACK_PATH {
            let _ = respond(&mut stream, "404 Not Found", &page(Page::NotFound));
            return None;
        }
        let params = parse_query(query);
        let get = |key: &str| {
            params
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        };
        // Another sign-in's answer (an old tab): not ours.
        if get("state").as_deref() != Some(self.state.as_str()) {
            let _ = respond(&mut stream, "400 Bad Request", &page(Page::Stale));
            return None;
        }
        let callback = match (get("code"), get("error")) {
            (Some(code), None) if !code.is_empty() => Callback::Code(code),
            (_, error) => Callback::Error {
                error: error.unwrap_or_else(|| "no_code".to_owned()),
                description: get("error_description").unwrap_or_default(),
            },
        };
        let shown = match &callback {
            Callback::Code(_) => Page::SignedIn,
            Callback::Error { error, .. } if error == "access_denied" => Page::Cancelled,
            Callback::Error { .. } => Page::Failed,
        };
        let _ = respond(&mut stream, "200 OK", &page(shown));
        Some(callback)
    }

    /// The code → the ID token, at the identity server.
    fn redeem(&self, code: &str) -> Result<String, SignInError> {
        #[derive(Deserialize)]
        struct Tokens {
            id_token: Option<String>,
        }
        #[derive(Deserialize)]
        struct OAuthError {
            error: String,
            #[serde(default)]
            error_description: String,
        }
        let mut response = agent()
            .post(&self.token_endpoint)
            .send_form([
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", self.redirect_uri.as_str()),
                ("client_id", self.client_id.as_str()),
                ("code_verifier", self.verifier.as_str()),
            ])
            .map_err(|e| SignInError::Unreachable(format!("token endpoint: {e}")))?;
        let status = response.status().as_u16();
        if status != 200 {
            let error: Option<OAuthError> = response.body_mut().read_json().ok();
            return Err(match error {
                // The code was used or is too old.
                Some(e) if e.error == "invalid_grant" => SignInError::Expired,
                Some(e) => SignInError::Refused(format!("{}: {}", e.error, e.error_description)),
                None => SignInError::Unreachable(format!("token endpoint: HTTP {status}")),
            });
        }
        let tokens: Tokens = response
            .body_mut()
            .read_json()
            .map_err(|e| SignInError::Unreachable(format!("token endpoint: {e}")))?;
        tokens
            .id_token
            .ok_or_else(|| SignInError::Refused("no ID token".to_owned()))
    }
}

/// Whether `id_token`'s `nonce` claim is `nonce`. The token came straight
/// from the identity server over TLS (OIDC Core §3.1.3.7: its signature is
/// for Kizuna's server to check, and it does).
fn nonce_matches(id_token: &str, nonce: &str) -> bool {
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

/// A failed call to Kizuna's server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiFailure {
    /// `None`: it didn't answer (or not in the contract's shape).
    pub code: Option<ErrorCode>,
    /// Safe to show.
    pub message: String,
}

impl ApiFailure {
    fn unreachable(why: impl std::fmt::Display) -> Self {
        Self {
            code: None,
            message: format!("Couldn't reach the server ({why})."),
        }
    }
}

fn call<T: serde::de::DeserializeOwned>(
    request: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<Option<T>, ApiFailure> {
    let mut response = request.map_err(ApiFailure::unreachable)?;
    let status = response.status().as_u16();
    if status == 204 {
        return Ok(None);
    }
    if (200..300).contains(&status) {
        return response
            .body_mut()
            .read_json()
            .map(Some)
            .map_err(|e| ApiFailure::unreachable(format!("unreadable answer: {e}")));
    }
    match response.body_mut().read_json::<ApiError>() {
        Ok(error) => Err(ApiFailure {
            code: Some(error.code),
            message: error.message,
        }),
        Err(_) => Err(ApiFailure::unreachable(format!("HTTP {status}"))),
    }
}

fn url(base_url: &str, path: &str) -> String {
    format!("{}{path}", base_url.trim_end_matches('/'))
}

/// The ID token → a Kizuna session.
fn exchange(base_url: &str, id_token: &str, device: DeviceInfo) -> Result<SignedIn, SignInError> {
    let request = ExchangeRequest {
        id_token: id_token.to_owned(),
        device,
    };
    match call::<SignedIn>(
        agent()
            .post(&url(base_url, EXCHANGE_PATH))
            .send_json(&request),
    ) {
        Ok(Some(signed_in)) => Ok(signed_in),
        Ok(None) => Err(SignInError::Unreachable("empty answer".to_owned())),
        Err(ApiFailure {
            code: Some(ErrorCode::AccountDisabled),
            ..
        }) => Err(SignInError::Disabled),
        Err(ApiFailure {
            code: None | Some(ErrorCode::Unavailable),
            message,
        }) => Err(SignInError::Unreachable(message)),
        Err(ApiFailure { message, .. }) => Err(SignInError::Refused(message)),
    }
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

/// Who the session belongs to.
///
/// # Errors
/// `Unauthenticated` once the session no longer works.
pub fn me(base_url: &str, token: &str) -> Result<Principal, ApiFailure> {
    call(
        agent()
            .get(&url(base_url, ME_PATH))
            .header("Authorization", &bearer(token))
            .call(),
    )?
    .ok_or_else(|| ApiFailure::unreachable("empty answer"))
}

/// Keeps `username` for good.
///
/// # Errors
/// `UsernameInvalid`, `UsernameTaken`, `UsernameFixed`, `Unauthenticated`.
pub fn confirm_username(
    base_url: &str,
    token: &str,
    username: &str,
) -> Result<Principal, ApiFailure> {
    call(
        agent()
            .post(&url(base_url, USERNAME_PATH))
            .header("Authorization", &bearer(token))
            .send_json(&ConfirmUsername {
                username: username.to_owned(),
            }),
    )?
    .ok_or_else(|| ApiFailure::unreachable("empty answer"))
}

/// Ends the session at the server (best effort: signing out here doesn't
/// wait for it).
///
/// # Errors
/// The server didn't answer.
pub fn sign_out(base_url: &str, token: &str) -> Result<(), ApiFailure> {
    call::<serde_json::Value>(
        agent()
            .post(&url(base_url, SIGN_OUT_PATH))
            .header("Authorization", &bearer(token))
            .send_empty(),
    )
    .map(|_| ())
}

/// This computer, as its owner sees it in their sessions.
#[must_use]
pub fn this_device(device_id: Option<String>) -> DeviceInfo {
    let name = std::env::var("KIZUNA_DEVICE_NAME")
        .ok()
        .or_else(host_name)
        .unwrap_or_else(|| "This computer".to_owned());
    DeviceInfo {
        name,
        platform: kizuna_contract_identity::Platform::current(),
        app_version: kizuna_build_info::RELEASE.to_owned(),
        device_id,
    }
}

fn host_name() -> Option<String> {
    let from_env = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok();
    let name = from_env.or_else(|| {
        std::process::Command::new("hostname")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
    })?;
    let name = name.trim().trim_end_matches(".local").to_owned();
    (!name.is_empty()).then_some(name)
}

// ── The page the browser shows ───────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
enum Page {
    SignedIn,
    Cancelled,
    Failed,
    Stale,
    NotFound,
}

/// A small page in Kizuna's colours, light or dark like the system. No
/// scripts, nothing loaded from anywhere.
fn page(which: Page) -> String {
    let (title, body) = match which {
        Page::SignedIn => (
            "You're signed in to Kizuna",
            "You can close this tab and go back to Kizuna.",
        ),
        Page::Cancelled => (
            "Sign-in cancelled",
            "Nothing changed. Go back to Kizuna to try again.",
        ),
        Page::Failed => (
            "Couldn't sign you in",
            "Go back to Kizuna: it says what happened and what to do.",
        ),
        Page::Stale => (
            "This sign-in link is out of date",
            "Go back to Kizuna and start signing in again.",
        ),
        Page::NotFound => ("Not found", "Go back to Kizuna."),
    };
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title><style>
:root{{color-scheme:light dark;--bg:#f7f7f8;--card:#fff;--text:#17171c;--muted:#5d5d6b;--accent:#5b5bd6}}
@media (prefers-color-scheme:dark){{:root{{--bg:#111113;--card:#1b1b1f;--text:#ededf0;--muted:#a0a0ab;--accent:#8d8df0}}}}
body{{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--bg);color:var(--text);font:16px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif}}
main{{background:var(--card);padding:40px 48px;border-radius:16px;max-width:420px;text-align:center;box-shadow:0 1px 3px rgba(0,0,0,.08)}}
.mark{{font-weight:700;letter-spacing:.02em;color:var(--accent);margin-bottom:12px}}
h1{{font-size:22px;margin:0 0 8px}}p{{margin:0;color:var(--muted)}}
</style></head><body><main><div class="mark">Kizuna</div><h1>{title}</h1><p>{body}</p></main></body></html>"#
    )
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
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

fn encode_query(pairs: &[(&str, String)]) -> String {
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
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| {
                Some((
                    hex_digit(*bytes.get(i + 1)?)?,
                    hex_digit(*bytes.get(i + 2)?)?,
                ))
            })
            .flatten();
        match (bytes[i], escaped) {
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

fn parse_query(query: &str) -> Vec<(String, String)> {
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
#[path = "sign_in_tests.rs"]
mod tests;
