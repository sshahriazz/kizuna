//! Signing in (slice 3.1, ADR 027): the app is a public OIDC client. The
//! errors, the authorization link and the query codec are portable
//! (`kizuna_client_core::sign_in`); the calls, the loopback port, PKCE's
//! hashing and randomness are here.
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
//! Only Kizuna's session token is kept (in the keychain, [`crate::keychain`]);
//! the identity server's tokens are dropped once exchanged.

use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kizuna_client_core::sign_in::{
    AuthorizationRequest, BROWSER_TIMEOUT, CALLBACK_PATH, ErrorCode, Principal, SignedIn,
    authorization_url, host_of,
};
use kizuna_contract_identity::{
    ApiError, ConfirmUsername, DeviceInfo, EXCHANGE_PATH, ExchangeRequest, ME_PATH,
    SIGN_IN_CONFIG_PATH, SIGN_OUT_PATH, SignInConfig, USERNAME_PATH,
};
use serde::Deserialize;

/// The portable shapes these calls answer with.
pub use kizuna_client_core::sign_in::{ApiFailure, Flow, SignInError};

mod loopback;
#[cfg(test)]
mod tests;

/// Each call to a server.
const CALL_TIMEOUT: Duration = Duration::from_secs(15);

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
    let url = authorization_url(&AuthorizationRequest {
        endpoint: &discovery.authorization_endpoint,
        client_id: &config.client_id,
        redirect_uri: &redirect_uri,
        scopes: &config.scopes,
        state: &state,
        nonce: &nonce,
        code_challenge: &challenge(&verifier),
        flow,
    });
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
