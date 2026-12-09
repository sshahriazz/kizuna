//! The connection's own messages: `gateway.ping`, what `Welcome` says
//! about the server, and why `Control.SignedOut` ended the sign-in.

use std::time::Duration;

use kizuna_client_core::backend::{IdError, ServerInfo, SignedOutReason};
use kizuna_contract_envelope::Welcome;

use super::Request;
use super::ids::maybe_id;

/// The round trip's command: no payload, answered with an empty yes.
const PING: &str = "gateway.ping";

/// The heartbeat interval when the server names none.
pub const DEFAULT_HEARTBEAT: Duration = Duration::from_secs(25);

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
