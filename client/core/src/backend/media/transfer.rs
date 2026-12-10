//! The file endpoints (slice 11.1): `POST` an upload's bytes with its
//! ticket's token, `GET` a file with a download link. Their paths, and
//! what a failure (the endpoint's status and its `MediaError`) means for
//! what to do next. The host makes the calls
//! (`kizuna-client-host-native`'s `media`); this is what every host
//! shares.

use std::time::Duration;

use kizuna_contract_media as wire;
pub use kizuna_contract_media::{MediaError, MediaErrorCode};

use super::AttachmentId;

/// A ticket with less than this left (ms) is begun again rather than
/// used: a large file may take longer than what is left.
pub const TICKET_MARGIN_MS: i64 = 60_000;
/// A download link with less than this left (ms) is asked for again
/// rather than handed out.
pub const LINK_MARGIN_MS: i64 = 30_000;
/// How long to wait before trying a busy server again when it doesn't
/// say (it says 2 s).
const BUSY_WAIT: Duration = Duration::from_secs(2);
/// Why a file that can't be read on this device didn't go (the client's
/// words: the server never saw it).
pub const CANT_READ_FILE: &str = "This file can't be read. Attach it again.";

/// The upload endpoint's path for `file` (`POST`, `Authorization:
/// Bearer` its ticket's token): what a ticket's path must be.
#[must_use]
pub fn upload_path(file: AttachmentId) -> String {
    wire::path_for(wire::UPLOAD_PATH, &file.to_string())
}

/// The download endpoint's path for `file` (`GET`, `?token=`): what a
/// download link's path starts with.
#[must_use]
pub fn download_path(file: AttachmentId) -> String {
    wire::path_for(wire::DOWNLOAD_PATH, &file.to_string())
}

/// Why a file didn't go up or come down: the endpoint's refusal, or the
/// server not reached (`code: None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferFailure {
    pub code: Option<MediaErrorCode>,
    /// Safe to show.
    pub message: String,
    /// `Retry-After`, when the server is busy.
    pub retry_after: Option<Duration>,
}

/// What to do after an upload failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// The same ticket again after this wait: refused before its token
    /// was spent (busy, or storage down for a moment).
    Again(Duration),
    /// Begin the file again: its token is spent or ran out, or the bytes
    /// broke off (the server marks such a file failed).
    BeginAgain,
    /// Nothing will make it go: show why.
    GiveUp,
}

impl TransferFailure {
    /// The server couldn't be reached, or broke off before answering.
    #[must_use]
    pub fn unreachable() -> Self {
        Self {
            code: None,
            message: wire::CANT_UPLOAD_NOW.to_owned(),
            retry_after: None,
        }
    }

    /// The file can't be read on this device (gone, or not the size it
    /// had when attached): nothing will make it go ([`Next::GiveUp`]).
    #[must_use]
    pub fn unreadable() -> Self {
        Self {
            code: Some(MediaErrorCode::NotFound),
            message: CANT_READ_FILE.to_owned(),
            retry_after: None,
        }
    }

    /// The endpoint's answer: `status`, its `MediaError` body if it had
    /// one, and its `Retry-After`. Without a body, the status says which
    /// refusal (the server's own mapping, `apps/kizuna/src/media_http.rs`).
    #[must_use]
    pub fn from_status(
        status: u16,
        body: Option<MediaError>,
        retry_after: Option<Duration>,
    ) -> Self {
        let Some(e) = body else {
            let code = match status {
                410 => Some(MediaErrorCode::Expired),
                413 => Some(MediaErrorCode::TooLarge),
                415 => Some(MediaErrorCode::NotAllowed),
                400 => Some(MediaErrorCode::Incomplete),
                404 => Some(MediaErrorCode::NotFound),
                429 => Some(MediaErrorCode::Busy),
                503 => Some(MediaErrorCode::Unavailable),
                _ => None,
            };
            return Self {
                code,
                retry_after,
                ..Self::unreachable()
            };
        };
        Self {
            code: Some(e.code),
            message: e.message,
            retry_after,
        }
    }

    /// What an upload that failed so should do next.
    #[must_use]
    pub fn next(&self) -> Next {
        match self.code {
            Some(MediaErrorCode::Busy | MediaErrorCode::Unavailable) => {
                Next::Again(self.retry_after.unwrap_or(BUSY_WAIT))
            }
            Some(MediaErrorCode::Expired | MediaErrorCode::Incomplete) | None => Next::BeginAgain,
            Some(
                MediaErrorCode::TooLarge | MediaErrorCode::NotAllowed | MediaErrorCode::NotFound,
            ) => Next::GiveUp,
        }
    }
}
