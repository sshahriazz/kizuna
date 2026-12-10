//! Files up and down (C24; slice 11.1): the engine's `Effect::Upload`
//! streamed to the server's upload endpoint, and a file read with its
//! download link. Blocking; run each off the UI thread, one thread per
//! stream.
//!
//! - **Streamed, never held.** The bytes go from the reader the host opens
//!   on `source` straight onto the socket, with the exact length up front
//!   (the server checks it), and come down into a writer the same way:
//!   no file is ever whole in memory.
//! - **Timeouts per phase**, not one for the call (a big file on a slow
//!   line takes long): connecting and the answer have their own, and the
//!   body gets a budget from its size at a floor speed, so a stalled line
//!   ends instead of hanging.
//! - **Stopped** when the engine says so (`Effect::StopUpload`): the flag
//!   is checked between reads, and the request breaks off.
//! - **No redirects:** the token is for this server only.
//! - What a failure means and what to do next is core's
//!   (`TransferFailure`, `Next`); the upload's answer is decoded by
//!   `kizuna-client-protocol`.

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use kizuna_client_core::backend::media::{MediaError, MediaFile, TransferFailure, UploadTicket};

/// Connecting to the server.
const CONNECT: Duration = Duration::from_secs(15);
/// From the last byte sent to the answer's headers (the server finishes
/// storing the file meanwhile).
const ANSWER: Duration = Duration::from_secs(60);
/// The slowest line a body is given time for, in bytes a second.
const FLOOR_SPEED: u64 = 32 * 1024;
/// The most of an answer's body read when it isn't the file (the upload's
/// answer, an error).
const ANSWER_MAX: u64 = 64 * 1024;
/// Progress is told at most every this many bytes (and at the end).
const PROGRESS_STEP: u64 = 256 * 1024;

/// Streams the `size_bytes` bytes of `body` to the server at `base_url`
/// with `ticket`, telling `progress` how many have gone every so often.
/// Stops early once `stop` is set.
///
/// # Errors
/// The endpoint's refusal ([`TransferFailure::from_status`]), or
/// [`TransferFailure::unreachable`] when the server wasn't reached, broke
/// off, answered what doesn't decode, or the upload was stopped.
pub fn upload(
    base_url: &str,
    ticket: &UploadTicket,
    body: impl Read,
    size_bytes: u64,
    stop: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<MediaFile, TransferFailure> {
    let mut reader = Counting {
        inner: body,
        size: size_bytes,
        sent: 0,
        told: 0,
        stop,
        progress: &mut progress,
    };
    let url = format!("{}{}", base_url.trim_end_matches('/'), ticket.path);
    let mut response = agent(budget(size_bytes))
        .post(&url)
        .header("Authorization", format!("Bearer {}", ticket.token))
        .header("Content-Type", "application/octet-stream")
        .header("Content-Length", size_bytes.to_string())
        .send(ureq::SendBody::from_reader(&mut reader))
        .map_err(|_| TransferFailure::unreachable())?;
    if response.status().is_success() {
        let answer = response
            .body_mut()
            .with_config()
            .limit(ANSWER_MAX)
            .read_to_vec()
            .map_err(|_| TransferFailure::unreachable())?;
        return kizuna_client_protocol::wire::uploaded_file(&answer)
            .map_err(|_| TransferFailure::unreachable());
    }
    Err(refusal(&mut response))
}

/// Reads the file at `path` (a download link's: the endpoint's path with
/// its token) from the server at `base_url` into `into`, at most `max`
/// bytes; how many came. Stops early once `stop` is set.
///
/// # Errors
/// The endpoint's refusal (a link no longer good says not found), or
/// [`TransferFailure::unreachable`] when the server wasn't reached, broke
/// off, sent more than `max`, `into` failed, or the read was stopped.
pub fn download(
    base_url: &str,
    path: &str,
    into: &mut impl Write,
    max: u64,
    stop: &AtomicBool,
) -> Result<u64, TransferFailure> {
    let url = format!("{}{path}", base_url.trim_end_matches('/'));
    let mut response = agent(budget(max))
        .get(&url)
        .call()
        .map_err(|_| TransferFailure::unreachable())?;
    if !response.status().is_success() {
        return Err(refusal(&mut response));
    }
    let mut reader = Counting {
        inner: response.body_mut().with_config().limit(max).reader(),
        // Its length is the answer's: told at its end only.
        size: u64::MAX,
        sent: 0,
        told: 0,
        stop,
        progress: &mut |_| {},
    };
    io::copy(&mut reader, into).map_err(|_| TransferFailure::unreachable())
}

/// An agent for one stream whose body may take `body` at most (also
/// the data export's, `compliance`).
pub(crate) fn agent(body: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(CONNECT))
        .timeout_send_body(Some(body))
        .timeout_recv_response(Some(ANSWER))
        .timeout_recv_body(Some(body))
        .user_agent(concat!("kizuna-desktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// The time `size_bytes` take at the floor speed, and a minute more.
pub(crate) fn budget(size_bytes: u64) -> Duration {
    Duration::from_secs(60 + size_bytes / FLOOR_SPEED)
}

/// An error status: its `MediaError` body, if it has one, and its
/// `Retry-After` (seconds).
fn refusal(response: &mut ureq::http::Response<ureq::Body>) -> TransferFailure {
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    let body = response
        .body_mut()
        .with_config()
        .limit(ANSWER_MAX)
        .read_to_vec()
        .ok()
        .and_then(|bytes| serde_json::from_slice::<MediaError>(&bytes).ok());
    TransferFailure::from_status(status, body, retry_after)
}

/// A reader that counts what passes, tells it every so often, and stops
/// when asked.
struct Counting<'a, R> {
    inner: R,
    /// The body's length: once all of it is read, that is told (the
    /// request may never read past it).
    size: u64,
    sent: u64,
    told: u64,
    stop: &'a AtomicBool,
    progress: &'a mut dyn FnMut(u64),
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::other("stopped"));
        }
        let n = self.inner.read(buf)?;
        self.sent = self
            .sent
            .saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
        let ended = (n == 0 || self.sent >= self.size) && self.sent != self.told;
        if ended || self.sent >= self.told.saturating_add(PROGRESS_STEP) {
            self.told = self.sent;
            (self.progress)(self.sent);
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests;
