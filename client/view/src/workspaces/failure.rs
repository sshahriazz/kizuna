//! A command's failure as the workspace screens show it: the words, and
//! whether Try again may help (the engine's retry policy decides).

use kizuna_client_core::backend::{BackendError, Refusal};
use kizuna_client_engine::Outcome;
use kizuna_client_engine::retry::{Shown, policy};

/// What went wrong, for a screen to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The server's (or the check's) words.
    pub text: String,
    /// Trying again may work (the connection, the server busy, too fast).
    pub retry: bool,
    /// What was typed breaks a rule: the words go beside the field.
    pub invalid: bool,
}

impl Failure {
    /// The answer `error`.
    #[must_use]
    pub fn of(error: &BackendError) -> Self {
        let shown = policy(error).shown;
        Self {
            text: error.message().to_owned(),
            retry: matches!(shown, Shown::TryAgain | Shown::SlowDown),
            invalid: shown == Shown::Invalid,
        }
    }

    /// Refused here, before anything went.
    #[must_use]
    pub fn refused(refusal: &Refusal) -> Self {
        Self::of(&BackendError::Refused(refusal.clone()))
    }

    /// Words a check made here (the name, the code): beside the field.
    #[must_use]
    pub fn invalid(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            retry: false,
            invalid: true,
        }
    }
}

/// What sending an intent came to: the command's id, or why nothing went.
/// `Done` and `Unchanged` (nothing to wait for) give neither.
pub fn sent(outcome: &Outcome) -> Result<Option<kizuna_client_core::backend::CommandId>, Failure> {
    match outcome {
        Outcome::Sent(id) => Ok(Some(*id)),
        Outcome::Refused(refusal) => Err(Failure::refused(refusal)),
        _ => Ok(None),
    }
}
