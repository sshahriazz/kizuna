//! Choose your username (catalog slice 3.1, `identity.confirm_username`): once, right after a
//! new account's first sign-in; then it is fixed (owner decision 2026-12-05). The field starts
//! with the server's proposal (the identity server's login name, already made into a username);
//! the rules checklist ticks as people type (docs/04 §9.3); Continue checks the whole name with
//! the contract's rule ([`check_username`]) and the server has the last word (taken, reserved).
//!
//! [`UsernameForm`] is the form's own state: the host sends what [`UsernameForm::submit`] gives
//! (`POST /v1/identity/username`, `kizuna_session::Session::confirm_username`) and hands back
//! the answer ([`UsernameForm::answered`]).

use kizuna_client_core::sign_in::{ApiFailure, ErrorCode, Principal, USERNAME_LEN, check_username};

/// The headline (v1's).
pub const TITLE: &str = "Choose your username";
/// The sentences under it (v1's two lines, as docs/04 §9.10's one or two sentences).
pub const INTRO: &str = "It's how people find and mention you, like @sam. You can change your \
                         display name any time, but not this.";
/// The field (v1's).
pub const FIELD: &str = "Username";
/// The checklist's name, for screen readers. Not in docs/04 yet.
pub const RULES: &str = "Username rules";
/// The length rule (v1's hint, split into the checklist's lines).
pub const RULE_LENGTH: &str = "3 to 32 characters";
/// The characters rule (v1's hint).
pub const RULE_CHARACTERS: &str = "Lowercase letters, digits, _ and .";
/// The button (v1's).
pub const CONTINUE: &str = "Continue";
/// Said while the server keeps it. Not in docs/04 yet (v1's).
pub const SAVING: &str = "Saving your username…";
/// The session ended while choosing (v1's).
pub const SIGNED_OUT: &str = "You were signed out. Sign in again to continue.";
/// The account is turned off (the server's `account_disabled`; the app's own words for it).
pub const DISABLED: &str = "Your account is turned off. Ask a workspace admin to turn it back on.";

/// "You're @ada.", said once it is kept (v1's).
#[must_use]
pub fn kept(username: &str) -> String {
    format!("You're @{username}.")
}

/// The name in `raw`: trimmed, without a leading `@`.
#[must_use]
pub fn chosen(raw: &str) -> &str {
    let raw = raw.trim();
    raw.strip_prefix('@').unwrap_or(raw)
}

/// Each rule of the checklist for `raw`, and whether it is met.
#[must_use]
pub fn rules(raw: &str) -> [(&'static str, bool); 2] {
    let name = chosen(raw);
    let characters = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.');
    [
        (RULE_LENGTH, USERNAME_LEN.contains(&name.len())),
        (RULE_CHARACTERS, characters),
    ]
}

/// What went wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Safe to show: the contract's words, or the server's.
    pub text: String,
    /// Trying again may work (the server down or busy): under the button, with Try again.
    /// Otherwise the name breaks a rule or is taken: beside the field.
    pub retry: bool,
}

/// What the server's answer came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Kept: who the person is now (their username confirmed).
    Kept(Principal),
    /// Chosen already, on another device: go on as they are.
    Fixed,
    /// Not kept: [`UsernameForm::problem`] says why.
    Refused,
    /// The session no longer works (or the account is turned off): the session ends, and the
    /// sign-in says `notice`.
    SignedOut { notice: &'static str },
}

/// The username form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UsernameForm {
    saving: bool,
    problem: Option<Problem>,
}

impl UsernameForm {
    /// The server is keeping it.
    #[must_use]
    pub const fn is_saving(&self) -> bool {
        self.saving
    }

    /// Why the last Continue didn't keep it.
    #[must_use]
    pub const fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    /// The person typed: a rule broken beside the field goes until the next Continue.
    pub fn typed(&mut self) -> bool {
        if self.problem.as_ref().is_some_and(|p| !p.retry) {
            self.problem = None;
            return true;
        }
        false
    }

    /// Continue with `raw` typed: the name to send, or the rule it breaks (nothing while one
    /// is on its way).
    pub fn submit(&mut self, raw: &str) -> Option<String> {
        if self.saving {
            return None;
        }
        let name = chosen(raw);
        if let Err(why) = check_username(name) {
            self.problem = Some(Problem {
                text: why.to_owned(),
                retry: false,
            });
            return None;
        }
        self.problem = None;
        self.saving = true;
        Some(name.to_owned())
    }

    /// The server answered.
    pub fn answered(&mut self, answer: Result<Principal, ApiFailure>) -> Answer {
        self.saving = false;
        match answer {
            Ok(principal) => Answer::Kept(principal),
            Err(failure) => match failure.code {
                Some(ErrorCode::UsernameFixed) => Answer::Fixed,
                // Not a name problem: nothing to show beside the field.
                Some(ErrorCode::Unauthenticated | ErrorCode::InvalidToken) => {
                    Answer::SignedOut { notice: SIGNED_OUT }
                }
                Some(ErrorCode::AccountDisabled) => Answer::SignedOut { notice: DISABLED },
                code => {
                    let retry = matches!(
                        code,
                        None | Some(ErrorCode::Unavailable | ErrorCode::RateLimited)
                    );
                    self.problem = Some(Problem {
                        text: failure.message,
                        retry,
                    });
                    Answer::Refused
                }
            },
        }
    }
}
