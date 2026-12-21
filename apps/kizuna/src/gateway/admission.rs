//! Who may connect, and as whom (slice 2.2): the app's version against
//! `[clients]`, and its session token checked with the identity module.
//! The handshake in [`super`] acts on the answer.

use std::cmp::Ordering;
use std::time::Duration;

use axum::extract::ws::close_code;
use kizuna_contract_envelope::{Hello, PROTOCOL, SignedOutReason, UpdateRequired, Welcome};
use kizuna_module_identity::{Identity, Resolved};

use super::{HEARTBEAT_INTERVAL_MS, registry};

/// How long checking a session token may take.
const SESSION_CHECK_TIMEOUT: Duration = Duration::from_secs(3);

/// Which apps may connect (from `[clients]`).
#[derive(Debug, Clone)]
pub struct Policy {
    pub min_client_version: semver::Version,
    pub release_url: String,
    /// The scheme the apps register (an invite link's page opens them with it).
    pub app_scheme: String,
}

impl Policy {
    #[must_use]
    pub fn from_config(clients: &kizuna_config::ClientsConfig) -> Self {
        Self {
            min_client_version: clients.min_version.clone(),
            release_url: clients.release_url.clone(),
            app_scheme: clients.app_scheme.clone(),
        }
    }
}

/// Who the `Hello` says is signed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    /// No session token: a signed-out app.
    SignedOut,
    /// The person behind a live session.
    Person(Resolved),
    /// The token no longer works: tell the app to sign in again.
    Ended(SignedOutReason),
    /// Can't check it now: try again shortly.
    Unavailable,
}

/// Checks `token` (empty: signed out).
pub async fn sign_in(identity: &Identity, token: &[u8]) -> SignIn {
    if token.is_empty() {
        return SignIn::SignedOut;
    }
    // Tokens are ASCII; anything else can't be one of ours.
    let Ok(token) = std::str::from_utf8(token) else {
        return SignIn::Ended(SignedOutReason::Unknown);
    };
    let checked = tokio::time::timeout(SESSION_CHECK_TIMEOUT, identity.resolve(token)).await;
    match checked {
        Ok(Ok(resolved)) => SignIn::Person(resolved),
        Ok(Err(kizuna_module_identity::Error::Unauthenticated(end))) => {
            SignIn::Ended(registry::reason_of(end))
        }
        Ok(Err(kizuna_module_identity::Error::AccountDisabled)) => {
            SignIn::Ended(SignedOutReason::AccountDisabled)
        }
        Ok(Err(err)) => {
            tracing::error!(error = %err, "session check failed");
            SignIn::Unavailable
        }
        Err(_) => {
            tracing::error!("session check timed out");
            SignIn::Unavailable
        }
    }
}

/// The answer to one `Hello`.
#[derive(Debug, Clone, PartialEq)]
pub enum Admission {
    Welcome(Welcome),
    UpdateRequired(UpdateRequired),
    /// Close the socket with this code and reason (no frame).
    Refused(u16, &'static str),
}

impl Admission {
    pub(super) fn outcome(&self) -> &'static str {
        match self {
            Self::Welcome(_) => "welcome",
            Self::UpdateRequired(_) => "update_required",
            Self::Refused(..) => "refused",
        }
    }
}

/// Decides how to answer `hello`, sent in a frame of protocol `protocol`.
/// A `Welcome` has no session id yet: the session gets one as it starts.
#[must_use]
pub fn admit(policy: &Policy, protocol: u32, hello: &Hello) -> Admission {
    let update = || {
        Admission::UpdateRequired(UpdateRequired {
            min_client_version: policy.min_client_version.to_string(),
            release_url: policy.release_url.clone(),
            protocol: PROTOCOL,
        })
    };
    match protocol.cmp(&PROTOCOL) {
        Ordering::Greater => {
            return Admission::Refused(close_code::PROTOCOL, "this server is older than the app");
        }
        Ordering::Less => return update(),
        Ordering::Equal => {}
    }
    let Ok(version) = semver::Version::parse(&hello.client_version) else {
        return Admission::Refused(close_code::POLICY, "client_version is not a version");
    };
    // A pre-release build (0.2.0-dev.3) counts as its release (0.2.0).
    let release = semver::Version::new(version.major, version.minor, version.patch);
    if release < policy.min_client_version {
        return update();
    }
    Admission::Welcome(Welcome {
        protocol: PROTOCOL,
        server_version: kizuna_build_info::LONG_VERSION.to_owned(),
        min_client_version: policy.min_client_version.to_string(),
        heartbeat_interval_ms: HEARTBEAT_INTERVAL_MS,
        session_id: Vec::new(),
        // Set as the session starts: resumed, or asked to and couldn't.
        resync: false,
        principal_id: Vec::new(),
        resume_token: Vec::new(),
        resumed: false,
        replay_last_seq: 0,
        // Set once the caller is known.
        presence_kept: false,
    })
}
