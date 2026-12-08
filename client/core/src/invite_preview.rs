//! An invite before signing in (slice 4.2): what a link or code is, and why
//! there's no preview. The `GET /v1/invites/{code}` itself is
//! `kizuna_client_host_native::invite_preview` (contract:
//! `kizuna_contract_directory::invites`).

use kizuna_contract_directory::invites::{InviteErrorCode, Parsed, parse};

/// Why there's no preview: safe to show as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewFailure {
    /// `None`: the server didn't answer, or not in a way understood.
    pub code: Option<InviteErrorCode>,
    pub message: String,
}

impl PreviewFailure {
    /// The server didn't answer, or not in a way understood.
    #[must_use]
    pub fn unreachable() -> Self {
        Self {
            code: None,
            message: "Couldn't reach the server. Check your connection and try again.".to_owned(),
        }
    }
}

/// The invite code in `input` (a link or a code, any case, dashes or not).
///
/// # Errors
/// `Invalid`, with why, when `input` isn't a whole code (nothing to ask the
/// server).
pub fn code_of(input: &str) -> Result<String, PreviewFailure> {
    match parse(input) {
        Parsed::Code(code) => Ok(code),
        Parsed::Incomplete(why) | Parsed::Wrong(why) => Err(PreviewFailure {
            code: Some(InviteErrorCode::Invalid),
            message: why.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_or_a_code_gives_the_code() {
        assert_eq!(
            code_of("https://x.example/invite/8xk2-pq7m-4d9r"),
            Ok("8XK2PQ7M4D9R".to_owned())
        );
        assert_eq!(code_of("8XK2-PQ7M-4D9R"), Ok("8XK2PQ7M4D9R".to_owned()));
        let short = code_of("8XK2").unwrap_err();
        assert_eq!(short.code, Some(InviteErrorCode::Invalid));
        assert!(!short.message.is_empty());
    }
}
