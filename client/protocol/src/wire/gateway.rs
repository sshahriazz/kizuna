//! The connection's own messages: the `Hello` that opens it (asking to
//! resume a session, slice 2.4), `gateway.ping`, what `Welcome` says about
//! the server, the heartbeat's heads, and why `Control.SignedOut` ended
//! the sign-in.

use std::time::Duration;

use kizuna_client_core::backend::{ChannelId, IdError, ServerInfo, SessionStart, SignedOutReason};
use kizuna_contract_envelope::{Body, Device, Frame, Heartbeat, Hello, Welcome, frame};

use super::Request;
use super::ids::{id, maybe_id};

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
    hello_resuming(client, session_token, &[], 0)
}

/// [`hello`], asking to resume the session `resume_token` names (the
/// last `Welcome`'s), whose events up to `last_session_seq` arrived: the
/// server replays the rest. An empty token asks nothing. Secret, as the
/// session token is.
#[must_use]
pub fn hello_resuming(
    client: &ClientInfo,
    session_token: Option<&str>,
    resume_token: &[u8],
    last_session_seq: u64,
) -> Frame {
    frame(Body::Hello(Hello {
        client_version: client.client_version.clone(),
        session_token: session_token.unwrap_or_default().as_bytes().to_vec(),
        device: Some(Device {
            platform: client.platform.clone(),
            os_version: String::new(),
            channel: client.channel.clone(),
        }),
        resume_token: resume_token.to_vec(),
        last_session_seq: if resume_token.is_empty() {
            0
        } else {
            last_session_seq
        },
    }))
}

pub(super) fn ping() -> Request {
    Request::bare(PING)
}

/// What the server said about itself in `Welcome` (its resume token is
/// the connection's to keep: take it first).
///
/// # Errors
/// It names a bad principal (not 16 bytes, or nil): nobody may be taken
/// as signed in, so the connection is lost, not welcomed.
pub fn server_info(w: Welcome) -> Result<ServerInfo, IdError> {
    let start = if w.resumed {
        SessionStart::Resumed
    } else if w.resync {
        SessionStart::Resync
    } else {
        SessionStart::New
    };
    Ok(ServerInfo {
        start,
        principal_id: maybe_id(&w.principal_id)?,
        server_version: w.server_version,
        protocol: w.protocol,
        min_client_version: w.min_client_version,
        heartbeat_interval: match w.heartbeat_interval_ms {
            0 => DEFAULT_HEARTBEAT,
            ms => Duration::from_millis(ms.into()),
        },
        session_id: hex(&w.session_id),
        presence_kept: w.presence_kept,
    })
}

/// The heartbeat's heads, each channel's newest seq; one with a bad
/// channel id is left out (the error says why, for the log).
#[must_use]
pub fn heads(beat: Heartbeat) -> (Vec<(ChannelId, u64)>, Option<IdError>) {
    let mut bad = None;
    let heads = beat
        .heads
        .into_iter()
        .filter_map(|h| match id(&h.channel_id) {
            Ok(channel) => Some((channel, h.seq)),
            Err(e) => {
                bad.get_or_insert(e);
                None
            }
        })
        .collect();
    (heads, bad)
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
