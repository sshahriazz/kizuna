//! The server's error frame (`kizuna.v1.Error`) as the app keeps it: the
//! one place a wire error becomes core's [`ApiError`]. Nothing is dropped:
//! the code as sent (one this build doesn't know stays
//! [`ServerCode::Unknown`]), the words, the wait and the error id. A plain
//! function of the frame, so it moves with the rest of the wire mapping
//! (C12, `client/protocol`).
//!
//! [`ServerCode::Unknown`]: kizuna_client_core::backend::ServerCode::Unknown

use std::time::Duration;

use kizuna_client_core::backend::{ApiError, ServerCode};
use kizuna_contract_envelope::Error;

/// Core's [`ApiError`] for the server's `error`. A wait of 0 ms and an
/// empty error id are proto3's "not sent", so they become `None`.
#[must_use]
pub fn api_error(error: Error) -> ApiError {
    ApiError {
        code: ServerCode::from_wire(error.code),
        message: error.message,
        retry_after: (error.retry_after_ms > 0)
            .then(|| Duration::from_millis(error.retry_after_ms.into())),
        error_id: (!error.error_id.is_empty()).then_some(error.error_id),
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::ErrorCode;
    use kizuna_contract_envelope::v1::reply;
    use kizuna_contract_envelope::{Body, decode};

    use super::*;

    /// The contract's golden error reply (`contracts/envelope/golden`),
    /// decoded as the live backend decodes it: every field arrives.
    #[test]
    fn the_golden_error_frame_arrives_whole() {
        let bytes = include_bytes!("../../../contracts/envelope/golden/reply-error.bin");
        let Ok(frame) = decode(bytes) else {
            panic!("the golden frame decodes")
        };
        let Some(Body::Reply(reply)) = frame.body else {
            panic!("a reply")
        };
        let Some(reply::Result::Error(error)) = reply.result else {
            panic!("an error")
        };
        assert_eq!(
            api_error(error),
            ApiError {
                code: ServerCode::Known(ErrorCode::RateLimited),
                message: "Slow down".into(),
                retry_after: Some(Duration::from_millis(1_500)),
                error_id: Some("01938a5c7e0070008000000000000002".into()),
            }
        );
    }

    /// Every code survives: the ones the contract names are known, and a
    /// newer server's (or none, 0) is kept as sent, never dropped or
    /// turned into words.
    #[test]
    fn every_code_survives() {
        for raw in -1..=64 {
            let got = api_error(Error {
                code: raw,
                message: "No.".into(),
                retry_after_ms: 0,
                error_id: "e".into(),
            });
            assert_eq!(got.code.raw(), raw);
            assert_eq!(got.message, "No.");
            assert_eq!(got.error_id.as_deref(), Some("e"));
            match ErrorCode::try_from(raw) {
                Ok(ErrorCode::Unspecified) | Err(_) => {
                    assert_eq!(got.code, ServerCode::Unknown(raw));
                }
                Ok(code) => assert_eq!(got.code, ServerCode::Known(code)),
            }
        }
    }

    #[test]
    fn no_wait_and_no_id_are_none() {
        let got = api_error(Error {
            code: ErrorCode::Unavailable.into(),
            message: "Down.".into(),
            retry_after_ms: 0,
            error_id: String::new(),
        });
        assert_eq!(got, ApiError::new(ErrorCode::Unavailable, "Down."));
    }
}
