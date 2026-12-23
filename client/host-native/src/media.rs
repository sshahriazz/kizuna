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
//!   is checked between reads, and the request breaks off. A download
//!   runs its request on a thread of its own and hands its bytes over in
//!   chunks, so the caller looks at the flag every [`STOP_LOOK`] even while
//!   the line is stalled (no byte coming, or no answer yet): stopped, it
//!   breaks off at once, and the stalled request ends with its timeout,
//!   its bytes going nowhere. A body that stops coming is broken off
//!   after [`STALL`] with no byte, and a picture-sized read waits
//!   [`ANSWER_SMALL`] for its answer, not [`ANSWER`]. So that reads left
//!   on stalled lines can't pile threads up, past [`LEFT_MAX`] of them a
//!   new read fails at once (its caller tries again later); live reads
//!   never wait on them. (Where the bytes come from is the caller's `base_url` and
//!   `path`: object storage later, unchanged here.)
//! - **No redirects:** the token is for this server only.
//! - What a failure means and what to do next is core's
//!   (`TransferFailure`, `Next`); the upload's answer is decoded by
//!   `kizuna-client-protocol`.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use kizuna_client_core::backend::media::{MediaError, MediaFile, TransferFailure, UploadTicket};

/// Connecting to the server.
const CONNECT: Duration = Duration::from_secs(15);
/// From the last byte sent to the answer's headers (the server finishes
/// storing the file meanwhile).
const ANSWER: Duration = Duration::from_secs(60);
/// The answer's wait for a read of at most [`SMALL`] bytes (a picture).
pub const ANSWER_SMALL: Duration = Duration::from_secs(20);
/// A read this big at most is picture-sized.
const SMALL: u64 = 16 * 1024 * 1024;
/// Download threads left behind (stopped or stalled, their lines still open), at most.
pub const LEFT_MAX: usize = 32;
/// The download threads left behind now.
static ABANDONED: Abandoned = Abandoned::new(LEFT_MAX);
/// A body that has begun is broken off after this long with no byte.
pub const STALL: Duration = Duration::from_secs(15);
/// The slowest line a body is given time for, in bytes a second.
const FLOOR_SPEED: u64 = 32 * 1024;
/// The most of an answer's body read when it isn't the file (the upload's
/// answer, an error).
const ANSWER_MAX: u64 = 64 * 1024;
/// Progress is told at most every this many bytes (and at the end).
const PROGRESS_STEP: u64 = 256 * 1024;
/// How often a download waiting on the line looks at its stop flag.
pub const STOP_LOOK: Duration = Duration::from_millis(100);
/// The most bytes a download's thread reads at once (one chunk handed over).
const CHUNK: usize = 64 * 1024;
/// Chunks read ahead of the writer, at most.
const CHUNKS_AHEAD: usize = 4;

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
/// bytes; how many came. Stops once `stop` is set, within [`STOP_LOOK`],
/// even while the line is stalled: the request runs on a thread of its
/// own, and `into` is written here, a chunk at a time.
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
    read_into(url, into, max, stop, &ABANDONED, STALL)
}

/// [`download`] from `url`, its left-behind threads counted in `abandoned`, broken off after
/// `stall` with no byte once the body has begun.
fn read_into(
    url: String,
    into: &mut impl Write,
    max: u64,
    stop: &AtomicBool,
    abandoned: &'static Abandoned,
    stall: Duration,
) -> Result<u64, TransferFailure> {
    // Too many stopped reads still hang on stalled lines: this one fails at once (the
    // caller tries again later) rather than piling up another thread.
    if abandoned.full() {
        return Err(TransferFailure::unreachable());
    }
    let (chunks, came) = mpsc::sync_channel(CHUNKS_AHEAD);
    let thread = Arc::new(AtomicU8::new(RUNNING));
    let ours = Arc::clone(&thread);
    std::thread::Builder::new()
        .name("kizuna-download".into())
        .spawn(move || {
            fetch(&url, max, &chunks);
            // Left behind, it is counted no more once its line gives.
            if ours.swap(DONE, Ordering::AcqRel) == LEFT {
                abandoned.count.fetch_sub(1, Ordering::AcqRel);
            }
        })
        .map_err(|_| TransferFailure::unreachable())?;
    // Leaves the thread behind (dropping the receiver ends it at its next chunk).
    let leave = |failure: TransferFailure| {
        if thread
            .compare_exchange(RUNNING, LEFT, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            abandoned.count.fetch_add(1, Ordering::AcqRel);
        }
        Err(failure)
    };
    let answer = if max <= SMALL { ANSWER_SMALL } else { ANSWER };
    // Until the answer comes, the answer's wait; then `stall` from each chunk.
    let mut due = Instant::now() + CONNECT + answer;
    let mut written: u64 = 0;
    loop {
        if stop.load(Ordering::Relaxed) || Instant::now() >= due {
            return leave(TransferFailure::unreachable());
        }
        match came.recv_timeout(STOP_LOOK) {
            Ok(Chunk::Answered) => due = Instant::now() + stall,
            Ok(Chunk::Bytes(bytes)) => {
                if into.write_all(&bytes).is_err() {
                    return leave(TransferFailure::unreachable());
                }
                written = written.saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
                due = Instant::now() + stall;
            }
            Ok(Chunk::End) => return Ok(written),
            Ok(Chunk::Failed(failure)) => return Err(failure),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(TransferFailure::unreachable()),
        }
    }
}

/// A download thread runs, was left behind (stopped, stalled), or is done.
const RUNNING: u8 = 0;
const LEFT: u8 = 1;
const DONE: u8 = 2;

/// Download threads left behind and still alive (their lines stalled), at most [`LEFT_MAX`]
/// before new reads fail at once. Live reads are the caller's to bound (the kit's loader runs
/// a few at a time).
pub(crate) struct Abandoned {
    count: AtomicUsize,
    max: usize,
}

impl Abandoned {
    pub(crate) const fn new(max: usize) -> Self {
        Self {
            count: AtomicUsize::new(0),
            max,
        }
    }

    fn full(&self) -> bool {
        self.count.load(Ordering::Acquire) >= self.max
    }

    /// The threads left behind now.
    #[cfg(test)]
    pub(crate) fn left(&self) -> usize {
        self.count.load(Ordering::Acquire)
    }
}

/// What a download's thread hands over.
enum Chunk {
    /// The answer's headers came, a success: the body follows.
    Answered,
    Bytes(Vec<u8>),
    /// All of it came.
    End,
    Failed(TransferFailure),
}

/// A download's thread: asks for `url` and hands its body over in chunks,
/// at most `max` bytes, until it ends, fails or nobody takes them.
fn fetch(url: &str, max: u64, chunks: &SyncSender<Chunk>) {
    let answer = if max <= SMALL { ANSWER_SMALL } else { ANSWER };
    let mut response = match agent_waiting(budget(max), answer).get(url).call() {
        Ok(response) => response,
        Err(_) => {
            let _ = chunks.send(Chunk::Failed(TransferFailure::unreachable()));
            return;
        }
    };
    if !response.status().is_success() {
        let _ = chunks.send(Chunk::Failed(refusal(&mut response)));
        return;
    }
    if chunks.send(Chunk::Answered).is_err() {
        return;
    }
    let mut body = response.into_body().into_with_config().limit(max).reader();
    let mut buf = vec![0_u8; CHUNK];
    loop {
        let chunk = match body.read(&mut buf) {
            Ok(0) => Chunk::End,
            Ok(n) => Chunk::Bytes(buf[..n].to_vec()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => Chunk::Failed(TransferFailure::unreachable()),
        };
        let last = !matches!(chunk, Chunk::Bytes(_));
        // Nobody takes them (stopped): the request breaks off.
        if chunks.send(chunk).is_err() || last {
            return;
        }
    }
}

/// An agent for one stream whose body may take `body` at most (also
/// the data export's, `compliance`).
pub(crate) fn agent(body: Duration) -> ureq::Agent {
    agent_waiting(body, ANSWER)
}

/// [`agent`], waiting `answer` for the answer's headers.
fn agent_waiting(body: Duration, answer: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(CONNECT))
        .timeout_send_body(Some(body))
        .timeout_recv_response(Some(answer))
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
