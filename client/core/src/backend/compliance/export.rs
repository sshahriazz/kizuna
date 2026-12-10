//! The export's download endpoint (the catalog's
//! `compliance.download_export`, slice 14.1): `GET` a ready export's
//! archive with `Authorization: Bearer` and the session token of the
//! person who asked for it (no token in the URL), as often as they like
//! until it expires. Its path, and what a failure means. The host makes
//! the call (`kizuna-client-host-native`'s `compliance`), streaming the
//! archive into a file: never whole in memory.

use kizuna_contract_compliance as wire;

use super::DataRequestId;

/// Why an export can't be downloaded: not theirs, not ready, or expired
/// (the server's one answer for all three, `apps/kizuna/src/compliance_http.rs`).
pub const NOT_AVAILABLE: &str = "This export isn't available.";
/// The server wasn't reached, or broke off (the client's words).
pub const CANT_REACH: &str = "Your export couldn't be downloaded. Try again.";
/// The archive couldn't be written where it was to go (the client's
/// words: the server never knew).
pub const CANT_WRITE: &str = "Your export couldn't be saved there. Choose another place.";

/// The download endpoint's path for `request` (its id, hex with dashes).
#[must_use]
pub fn export_path(request: DataRequestId) -> String {
    wire::EXPORT_PATH.replace("{id}", &request.to_string())
}

/// Why an export didn't come down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExportFailure {
    /// `401`: the session no longer works: sign in again.
    SignedOut,
    /// `404`: not theirs, not ready or expired: the list is asked for
    /// again ([`ExportFailure::ask_again`]).
    NotAvailable,
    /// `503`: storage or keys are down for a moment: try again later.
    Unavailable,
    /// The server wasn't reached, broke off, sent more than the archive's
    /// size, or answered what no export is.
    Unreachable,
    /// It couldn't be written here.
    Unwritable,
}

impl ExportFailure {
    /// The endpoint's answer `status` (an error).
    #[must_use]
    pub fn from_status(status: u16) -> Self {
        match status {
            401 => Self::SignedOut,
            404 => Self::NotAvailable,
            503 => Self::Unavailable,
            _ => Self::Unreachable,
        }
    }

    /// Why, in words for people.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::SignedOut => "Sign in first.",
            Self::NotAvailable => NOT_AVAILABLE,
            Self::Unavailable => wire::CANT_EXPORT_NOW,
            Self::Unreachable => CANT_REACH,
            Self::Unwritable => CANT_WRITE,
        }
    }

    /// The server says the export isn't there to read: what it is now
    /// (expired, or another's) is asked for again.
    #[must_use]
    pub fn ask_again(self) -> bool {
        self == Self::NotAvailable
    }
}
