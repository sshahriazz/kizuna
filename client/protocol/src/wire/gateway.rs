//! The connection's own messages: the `Hello` that opens it,
//! `gateway.ping`, what `Welcome` says about the server, and why
//! `Control.SignedOut` ended the sign-in.

use std::time::Duration;

use kizuna_client_core::backend::{IdError, ServerInfo, SignedOutReason};
use kizuna_contract_envelope::{Body, Device, Frame, Hello, Welcome, frame};

use super::Request;
use super::ids::maybe_id;

/// The round trip's command: no payload, answered with an empty yes.
const PING: &str = "gateway.ping";

/// The heartbeat interval when the server names none.
const DEFAULT_HEARTBEAT: Duration = Duration::from_secs(25);

/// What this build tells the server about itself in `Hello` (shown in
/// session lists; never used for auth). The host knows it: portable code
/// doesn't ask the OS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientInfo {
    /// This build's version (semver), which the server compares with its
    /// minimum.
    pub client_version: String,
    /// The OS it runs on (`macos`, `windows`, `linux`, …).
    pub platform: String,
    /// The release channel (`dev`, `prod`).
    pub channel: String,
}

/// The `Hello` that opens a connection: who this build is, and the
/// session it signs in with (`None`: nobody, and the connection can only
/// ping). The token is secret: it goes nowhere else.
#[must_use]
pub fn hello(client: &ClientInfo, session_token: Option<&str>) -> Frame {
    frame(Body::Hello(Hello {
        client_version: client.client_version.clone(),
        session_token: session_token.unwrap_or_default().as_bytes().to_vec(),
        device: Some(Device {
            platform: client.platform.clone(),
            os_version: String::new(),
            channel: client.channel.clone(),
        }),
        ..Hello::default()
    }))
}

pub(super) fn ping() -> Request {
    Request::bare(PING)
}

/// What the server said about itself in `Welcome`.
///
/// # Errors
/// It names a bad principal (not 16 bytes, or nil): nobody may be taken
/// as signed in, so the connection is lost, not welcomed.
pub fn server_info(w: Welcome) -> Result<ServerInfo, IdError> {
    Ok(ServerInfo {
        principal_id: maybe_id(&w.principal_id)?,
        server_version: w.server_version,
        protocol: w.protocol,
        min_client_version: w.min_client_version,
        heartbeat_interval: match w.heartbeat_interval_ms {
            0 => DEFAULT_HEARTBEAT,
            ms => Duration::from_millis(ms.into()),
        },
        session_id: hex(&w.session_id),
    })
}

/// Why the server ended the sign-in, as the app keeps it.
#[must_use]
pub fn signed_out_reason(reason: kizuna_contract_envelope::SignedOutReason) -> SignedOutReason {
    use kizuna_contract_envelope::SignedOutReason as Wire;
    match reason {
        Wire::Expired => SignedOutReason::Expired,
        Wire::Revoked => SignedOutReason::Revoked,
        Wire::AccountDisabled => SignedOutReason::AccountDisabled,
        Wire::Unknown | Wire::Unspecified => SignedOutReason::Unknown,
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}
