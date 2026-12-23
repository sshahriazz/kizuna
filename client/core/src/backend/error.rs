//! Why a command didn't work ([`BackendError`]): the server said no
//! ([`ApiError`], with the server's own [`ErrorCode`]), this device didn't
//! send it ([`Refusal`]), or the answer couldn't be read.
//!
//! The server's code is kept as sent, never flattened into words: screens
//! choose "not allowed", "not found" or "try again" by it, and a code from
//! a newer server survives as [`ServerCode::Unknown`]. The wire frame
//! (`kizuna.v1.Error`) becomes an [`ApiError`] in one place, the live
//! backend's wire mapping (`kizuna_client_host_native`, later
//! `client/protocol`); the mock makes them as the server would.

use std::time::Duration;

/// The server's error codes (`kizuna.v1.ErrorCode`, the envelope
/// contract's): the shared type itself, not a copy, so a code the server
/// adds is known here as soon as the contract has it.
pub use kizuna_contract_envelope::ErrorCode;

use super::NOT_RESENT;

/// The code of a failed command, as the server sent it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServerCode {
    /// A code this build's contract names. Never
    /// [`ErrorCode::Unspecified`]: [`ServerCode::from_wire`] keeps that
    /// (0, "no code") as `Unknown(0)`.
    Known(ErrorCode),
    /// A number this build's contract doesn't name (a newer server's
    /// code), or 0: kept as sent, so nothing is lost.
    Unknown(i32),
}

impl ServerCode {
    /// The code in a frame's `code` field. Every value survives:
    /// `ServerCode::from_wire(raw).raw() == raw`.
    #[must_use]
    pub fn from_wire(raw: i32) -> Self {
        match ErrorCode::try_from(raw) {
            Ok(ErrorCode::Unspecified) | Err(_) => Self::Unknown(raw),
            Ok(code) => Self::Known(code),
        }
    }

    /// The number on the wire.
    #[must_use]
    pub fn raw(self) -> i32 {
        match self {
            Self::Known(code) => i32::from(code),
            Self::Unknown(raw) => raw,
        }
    }

    /// The code, if this build's contract names it.
    #[must_use]
    pub fn known(self) -> Option<ErrorCode> {
        match self {
            Self::Known(code) => Some(code),
            Self::Unknown(_) => None,
        }
    }
}

impl From<ErrorCode> for ServerCode {
    fn from(code: ErrorCode) -> Self {
        Self::from_wire(i32::from(code))
    }
}

impl PartialEq<ErrorCode> for ServerCode {
    fn eq(&self, other: &ErrorCode) -> bool {
        self.known() == Some(*other) && *other != ErrorCode::Unspecified
    }
}

/// The server's answer to a command it didn't do (`kizuna.v1.Error`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    /// What kind of no: screens choose their words and the retry policy by
    /// it.
    pub code: ServerCode,
    /// Why, in words safe to show.
    pub message: String,
    /// How long to wait before the same command may go again (sent with
    /// `RATE_LIMITED`); `None` when the server named no wait.
    pub retry_after: Option<Duration>,
    /// The server's id for this failure, which links to its logs and
    /// traces (for support); `None` when it sent none.
    pub error_id: Option<String>,
}

impl ApiError {
    /// A failure with `code` and `message`, no wait and no id.
    #[must_use]
    pub fn new(code: impl Into<ServerCode>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retry_after: None,
            error_id: None,
        }
    }

    /// The same, with the wait the server named.
    #[must_use]
    pub fn with_retry_after(mut self, wait: Duration) -> Self {
        self.retry_after = Some(wait);
        self
    }

    /// The same, with the server's id for it.
    #[must_use]
    pub fn with_error_id(mut self, id: impl Into<String>) -> Self {
        self.error_id = Some(id.into());
        self
    }
}

/// Why this device didn't send a command: a check made here, before
/// sending, distinct from anything the server said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// It breaks a rule checked here (empty, too long, a bad name): why,
    /// in the same words the server would use.
    Invalid(String),
    /// What this device knows of the person's rights doesn't allow it:
    /// why, in the server's words.
    Forbidden(String),
    /// The connection to the server had stopped; nothing went.
    NotConnected,
    /// Sent again ([`super::Backend::resend`]) as an id this backend never
    /// sent ([`NOT_RESENT`]).
    NotResent,
    /// It needs to know who is signed in (a message's author), and nobody
    /// is (C8: never an empty id in its place).
    NotSignedIn,
}

impl Refusal {
    /// Why, in words for people.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Invalid(why) | Self::Forbidden(why) => why,
            Self::NotConnected => "The connection stopped.",
            Self::NotResent => NOT_RESENT,
            Self::NotSignedIn => "Sign in first.",
        }
    }
}

/// Why a command didn't work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    /// The server said no, with its code.
    Api(ApiError),
    /// This device didn't send it.
    Refused(Refusal),
    /// The server answered, but not in a way this build can read (empty,
    /// malformed, or not the kind of answer asked for).
    NotUnderstood,
}

impl BackendError {
    /// Why, in words for people.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Api(e) => &e.message,
            Self::Refused(r) => r.message(),
            Self::NotUnderstood => "The server's answer wasn't understood.",
        }
    }

    /// The server's code, if the server said no.
    #[must_use]
    pub fn code(&self) -> Option<ServerCode> {
        match self {
            Self::Api(e) => Some(e.code),
            Self::Refused(_) | Self::NotUnderstood => None,
        }
    }

    /// Whether the server refused it for going too fast (nothing was done;
    /// the same command may go again after [`ApiError::retry_after`]).
    #[must_use]
    pub fn is_rate_limited(&self) -> bool {
        self.code() == Some(ServerCode::Known(ErrorCode::RateLimited))
    }

    /// Whether the channel's slow mode refused a send of yours (10.4): too
    /// soon after your last message there. The server paces each channel
    /// apart, so it is that channel's wait ([`ApiError::retry_after`]),
    /// not going too fast everywhere.
    #[must_use]
    pub fn is_slowed(&self) -> bool {
        matches!(self, Self::Api(e) if self.is_rate_limited()
            && e.message == super::messaging::limits::SLOWED)
    }

    /// Whether the server doesn't have the command (an older one than this
    /// app): the same answer every time, so it never goes again by itself.
    #[must_use]
    pub fn is_unsupported(&self) -> bool {
        matches!(self, Self::Api(e) if e.code == ErrorCode::Unavailable
            && e.message == super::CANT_DO_YET)
    }
}

impl From<ApiError> for BackendError {
    fn from(e: ApiError) -> Self {
        Self::Api(e)
    }
}

impl From<Refusal> for BackendError {
    fn from(r: Refusal) -> Self {
        Self::Refused(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number a frame's `code` can carry survives the trip into a
    /// [`ServerCode`] and back; those the contract names become `Known`
    /// (all but `Unspecified`), the rest `Unknown`, never dropped.
    #[test]
    fn every_code_survives_and_named_ones_are_known() {
        let mut known = Vec::new();
        for raw in (-2..=128).chain([i32::MIN, i32::MAX]) {
            let code = ServerCode::from_wire(raw);
            assert_eq!(code.raw(), raw, "{raw} kept as sent");
            match ErrorCode::try_from(raw) {
                Ok(ErrorCode::Unspecified) | Err(_) => {
                    assert_eq!(code, ServerCode::Unknown(raw));
                }
                Ok(named) => {
                    assert_eq!(code, ServerCode::Known(named));
                    known.push(named);
                }
            }
        }
        // Every code the contract names (by its wire name) is among them.
        assert_eq!(
            known.iter().map(|c| c.as_str_name()).collect::<Vec<_>>(),
            [
                "ERROR_CODE_UNAUTHENTICATED",
                "ERROR_CODE_FORBIDDEN",
                "ERROR_CODE_NOT_FOUND",
                "ERROR_CODE_INVALID",
                "ERROR_CODE_CONFLICT",
                "ERROR_CODE_RATE_LIMITED",
                "ERROR_CODE_UNAVAILABLE",
                "ERROR_CODE_INTERNAL",
            ],
            "a code the server adds shows here; give it its screen words and retry rule"
        );
    }

    #[test]
    fn unspecified_is_no_code_and_compares_to_nothing() {
        let none = ServerCode::from(ErrorCode::Unspecified);
        assert_eq!(none, ServerCode::Unknown(0));
        assert_eq!(none.known(), None);
        assert!(none != ErrorCode::Unspecified);
        assert!(ServerCode::from(ErrorCode::Forbidden) == ErrorCode::Forbidden);
        assert!(ServerCode::Unknown(99) != ErrorCode::Forbidden);
    }

    #[test]
    fn errors_say_why_and_keep_the_code() {
        let slow = BackendError::from(
            ApiError::new(ErrorCode::RateLimited, "Slow down")
                .with_retry_after(Duration::from_millis(1500))
                .with_error_id("01938a5c7e0070008000000000000002"),
        );
        assert_eq!(slow.message(), "Slow down");
        assert!(slow.is_rate_limited());
        assert_eq!(slow.code(), Some(ServerCode::Known(ErrorCode::RateLimited)));

        let refused = BackendError::from(Refusal::Invalid("Write something first.".into()));
        assert_eq!(refused.message(), "Write something first.");
        assert_eq!(refused.code(), None);
        assert!(!refused.is_rate_limited());
        assert_eq!(BackendError::from(Refusal::NotResent).message(), NOT_RESENT);
        assert_eq!(
            BackendError::from(Refusal::NotConnected).message(),
            "The connection stopped."
        );
        assert_eq!(
            BackendError::from(Refusal::NotSignedIn).message(),
            "Sign in first."
        );
        assert_eq!(
            BackendError::NotUnderstood.message(),
            "The server's answer wasn't understood."
        );
        let future = BackendError::from(ApiError::new(ServerCode::from_wire(42), "New."));
        assert_eq!(future.code(), Some(ServerCode::Unknown(42)));
    }
}
