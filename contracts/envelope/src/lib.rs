//! The wire envelope (slice 2.2; docs/01-SOFTWARE-DESIGN.md §5.2; ADR 035).
//!
//! Every WebSocket message is one binary [`Frame`]. The schema is
//! `proto/kizuna/v1/envelope.proto`; this crate is generated from it at build
//! time and adds the encode/decode rules both sides share: the protocol
//! version, and a size limit checked before decoding.
//!
//! Golden files (`golden/*.bin`) pin the wire bytes of every frame kind;
//! `UPDATE_GOLDEN=1 cargo test -p kizuna-contract-envelope` rewrites them.

/// Generated from `proto/kizuna/v1/envelope.proto`.
#[allow(clippy::all, missing_docs)]
pub mod v1 {
    include!(concat!(env!("OUT_DIR"), "/kizuna.v1.rs"));
}

pub mod text;

pub use prost::Message;
/// The `ok` of a [`Reply`] (a well-known type).
pub use prost_types::Any;
pub use v1::frame::Body;
pub use v1::{
    ChannelHead, Command, Control, Device, Error, ErrorCode, Event, Frame, Heartbeat, Hello,
    RateLimited, Reconnect, Reply, Resync, Scope, SignedOut, SignedOutReason, TraceContext,
    UpdateRequired, Welcome,
};

/// The protocol major version this build speaks: 0 until the first tester
/// build, with breaking changes allowed until then (ADR 035).
pub const PROTOCOL: u32 = 0;

/// The largest frame either side accepts. Bigger content (files, exports)
/// goes over HTTPS, never through the socket.
pub const MAX_FRAME_BYTES: usize = 1 << 20;

/// The WebSocket path on the server's public listener.
pub const WS_PATH: &str = "/ws";
/// What a server says, with `ERROR_CODE_UNAVAILABLE`, to a command it
/// doesn't have (a newer client's): asking again won't help until the
/// server is a newer one.
pub const CANT_DO_YET: &str = "This server can't do that yet";

/// How long the server remembers a command's idempotency key (slice 6.3):
/// a retry within this window is answered as the first time. The offline
/// outbox (6.7) replays a queued command on its own only while its key is
/// younger than this; an older one is shown as not sent (Retry or
/// Discard), since the server may have run it and forgotten the key.
pub const IDEMPOTENCY_WINDOW_HOURS: u32 = 24;

/// A frame of this protocol version.
#[must_use]
pub fn frame(body: Body) -> Frame {
    Frame {
        v: PROTOCOL,
        body: Some(body),
    }
}

/// The frame's bytes.
#[must_use]
pub fn encode(frame: &Frame) -> Vec<u8> {
    frame.encode_to_vec()
}

/// Why bytes are not a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// Over [`MAX_FRAME_BYTES`]; not decoded at all.
    TooLarge(usize),
    /// Not a valid frame.
    Malformed(String),
    /// A valid frame with no body.
    Empty,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge(n) => {
                write!(f, "frame of {n} bytes is over the {MAX_FRAME_BYTES} limit")
            }
            Self::Malformed(e) => write!(f, "malformed frame: {e}"),
            Self::Empty => f.write_str("frame has no body"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Decodes one frame: checks the size first, and that it has a body.
/// Never panics, whatever the bytes (fuzzed: `fuzz/`).
///
/// # Errors
/// [`DecodeError`] when the bytes are too many, malformed or empty.
pub fn decode(bytes: &[u8]) -> Result<Frame, DecodeError> {
    if bytes.len() > MAX_FRAME_BYTES {
        return Err(DecodeError::TooLarge(bytes.len()));
    }
    let frame = Frame::decode(bytes).map_err(|e| DecodeError::Malformed(e.to_string()))?;
    if frame.body.is_none() {
        return Err(DecodeError::Empty);
    }
    Ok(frame)
}

#[cfg(test)]
mod golden;
