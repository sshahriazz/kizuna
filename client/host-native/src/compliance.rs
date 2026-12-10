//! A ready data export downloaded (C25; slice 14.1, the catalog's
//! `compliance.download_export`): the engine's `Effect::DownloadExport`
//! streamed from the export endpoint into the file the person chose.
//! Blocking; run it off the UI thread, on a thread of its own.
//!
//! - **Streamed, never held:** the archive goes from the socket straight
//!   into the writer, a buffer at a time, and must be exactly its size
//!   (more is cut off, less is a download that broke off).
//! - **The session's token** in `Authorization: Bearer`, never in the URL;
//!   no redirects (the token is for this server only).
//! - **Timeouts per phase**, as media's (`media::agent`): the body gets a
//!   budget from its size at a floor speed.
//! - **Stopped** when the engine says so (`Effect::StopExport`): the flag
//!   is checked between reads.
//! - What a failure means is core's (`ExportFailure`): the endpoint's
//!   status, the server not reached, or the file not written.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use kizuna_client_core::backend::DataRequestId;
use kizuna_client_core::backend::compliance::{ExportFailure, export_path};

use crate::media::{agent, budget};

/// Read and written at a time.
const CHUNK: usize = 64 * 1024;

/// Downloads export `request`'s archive (`size_bytes` long) from the
/// server at `base_url` with the session `token` into `into`; how many
/// bytes were written. Stops early once `stop` is set.
///
/// # Errors
/// The endpoint's refusal ([`ExportFailure::from_status`]);
/// [`ExportFailure::Unreachable`] when the server wasn't reached, broke
/// off, sent more or less than the archive, or the download was stopped;
/// [`ExportFailure::Unwritable`] when `into` failed.
pub fn download_export(
    base_url: &str,
    token: &str,
    request: DataRequestId,
    into: &mut impl Write,
    size_bytes: u64,
    stop: &AtomicBool,
) -> Result<u64, ExportFailure> {
    let url = format!("{}{}", base_url.trim_end_matches('/'), export_path(request));
    let mut response = agent(budget(size_bytes))
        .get(&url)
        .header("Authorization", format!("Bearer {token}"))
        .call()
        .map_err(|_| ExportFailure::Unreachable)?;
    let status = response.status();
    if !status.is_success() {
        return Err(ExportFailure::from_status(status.as_u16()));
    }
    // One byte past the size tells a body that is too long.
    let mut body = response
        .body_mut()
        .with_config()
        .limit(size_bytes.saturating_add(1))
        .reader();
    let mut buf = vec![0; CHUNK];
    let mut written: u64 = 0;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(ExportFailure::Unreachable);
        }
        let n = body
            .read(&mut buf)
            .map_err(|_| ExportFailure::Unreachable)?;
        let Some(chunk) = buf.get(..n).filter(|c| !c.is_empty()) else {
            break;
        };
        written = written.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
        if written > size_bytes {
            return Err(ExportFailure::Unreachable);
        }
        into.write_all(chunk)
            .map_err(|_| ExportFailure::Unwritable)?;
    }
    into.flush().map_err(|_| ExportFailure::Unwritable)?;
    if written == size_bytes {
        Ok(written)
    } else {
        Err(ExportFailure::Unreachable)
    }
}

#[cfg(test)]
mod tests;
