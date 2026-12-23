//! The one retry policy (C17; plan step C3.7b): for every way a command
//! can fail, whether the engine sends it again by itself, how long it
//! waits first, and how the failure shows to the person reading the
//! screen. Decided by the server's error code ([`ErrorCode`]) and by what
//! kind of command it is ([`Kind`], one table: `kinds.rs`, beside
//! `requests.rs`); nothing else in the client retries a command on its
//! own.
//!
//! | Failure | Again by itself, for | Wait | Shown |
//! |---|---|---|---|
//! | `RATE_LIMITED` | keyed, read-only, set-state (still the newest for its state), latest-wins (still the latest) | the server's `retry_after` (else [`BACKOFF_BASE`] doubling) | [`Shown::SlowDown`] (your sends; the rest wait quietly) |
//! | `RATE_LIMITED` `SLOWED` (a channel's slow mode) | keyed (your sends) | the server's `retry_after`, however long | the channel's countdown (`slow_mode_remaining`); no "Slow down" |
//! | `UNAVAILABLE` | keyed, read-only, set-state (still the newest for its state), latest-wins (still the latest) | the server's `retry_after`, at least [`BACKOFF_BASE`]; else [`BACKOFF_BASE`] doubling | [`Shown::TryAgain`] |
//! | `UNAVAILABLE`, the server doesn't have the command (`CANT_DO_YET`) | never | | [`Shown::TryAgain`] |
//! | `INTERNAL` | keyed, read-only, set-state (still the newest for its state) | as `UNAVAILABLE` | [`Shown::TryAgain`] |
//! | `UNAUTHENTICATED` | never | | [`Shown::SignIn`] |
//! | `FORBIDDEN` | never | | [`Shown::NotAllowed`] |
//! | `NOT_FOUND` | never | | [`Shown::NotFound`] |
//! | `INVALID` | never | | [`Shown::Invalid`] |
//! | `CONFLICT` | never | | [`Shown::Conflict`] |
//! | a code this build doesn't know, or none (0) | never | | [`Shown::TryAgain`] |
//! | checked here: invalid / not allowed / nobody signed in | never | | [`Shown::Invalid`] / [`Shown::NotAllowed`] / [`Shown::SignIn`] |
//! | the connection had stopped; an id never sent; an answer not understood | never | | [`Shown::TryAgain`] |
//!
//! - **Which commands.** A command goes again under its own id, so with
//!   its own idempotency key ([`kizuna_client_core::backend::Backend::resend`]).
//!   That is only safe when the server dedupes the key ([`Kind::Keyed`]),
//!   when the command changes nothing ([`Kind::ReadOnly`]), when it only
//!   sets a state, so the same state sent twice changes nothing
//!   ([`Kind::SetState`]: a reaction, a pin, saved, read marks, a
//!   preference, a grant; the owner's rule D11, 2026-12-18), or when it
//!   replaces the whole of something and is still the latest of its kind
//!   ([`Kind::LatestWins`]). Both of the last two go again only while
//!   nothing newer was asked for the same state: an older one going again
//!   would undo the newer one, so a superseded one is answered with its
//!   failure instead (`kinds::target`); so is a message search another took
//!   the place of (its answer would show no more). A mutation the server doesn't
//!   dedupe and that does more than set a state is never sent again by
//!   itself ([`Kind::NotRetried`]).
//! - **Which codes.** `RATE_LIMITED` and `UNAVAILABLE` say the server did
//!   nothing and may later. `INTERNAL` is one request that failed inside
//!   the server (a handler that panicked answers it): docs/02's failure
//!   table says clients retry it idempotently, but it may have done part
//!   of a command before failing, so only keyed, read-only and set-state
//!   commands go again (setting a state again finishes what was begun). Every other code would get the same answer again, and a code
//!   this build doesn't know is shown, never guessed at.
//! - **The wait.** The server's `retry_after` when it names one; for
//!   `UNAVAILABLE` and `INTERNAL` never less than [`BACKOFF_BASE`] (a
//!   named 1 ms would otherwise go again a thousand times in
//!   [`HOLD_MAX`]), while `RATE_LIMITED`'s is as named (its queue lets one
//!   go at a time, each after the last is answered); else [`BACKOFF_BASE`],
//!   doubling per failure (1 s, 2 s, 4 s). Only failures without a named
//!   wait count against [`RETRIES`]; however many there are, a command is
//!   given up on once its next attempt would come later than [`HOLD_MAX`]
//!   after its first failure, and the failure shows. No
//!   jitter: the engine has no randomness, and commands fail at different
//!   moments anyway (the connection's reconnects are jittered by the
//!   host).
//! - **Going too fast** is a queue per class the server limits apart
//!   (your sends, and the rest): what it refused goes again oldest first,
//!   one at a time (the next once the last is answered). Your sends' queue
//!   goes after "Slow down" ends, and your sends written meanwhile wait
//!   behind it, never sent to be refused; the rest's goes at each one's
//!   wait, quietly, and never holds a send back. "Slow down" and its
//!   countdown are your sends': said once per episode; a send refused
//!   again only moves the countdown.
//! - **Slow mode is the channel's** (10.4): the server paces each channel
//!   apart, so a send it refused as too soon there
//!   ([`BackendError::is_slowed`]) waits for that channel's countdown
//!   alone, however long (it isn't a failure: the server named when it
//!   takes it), and goes then; your sends to that channel wait for the
//!   countdown, never sent to be refused, and those to other channels go
//!   as ever. "Slow down" stays for every other `RATE_LIMITED`.
//! - **Your messages stay in order.** While a send to a channel has failed
//!   and waits to go again, later sends to that channel wait behind it,
//!   and go in the order written.
//! - **A preferences change a newer one carries** (each change goes with
//!   those not confirmed yet) doesn't go again, whatever its own failure:
//!   its answer is the newer one's, and Ok as soon as any change that
//!   carried it lands.
//! - **While it waits** a command is still unanswered: nothing shows a
//!   failure, a send stays *sending*, and its [`crate::Notice::Replied`]
//!   comes once, when it lands or is given up on.

use std::time::Duration;

use kizuna_client_core::backend::{BackendError, ErrorCode, Refusal, ServerCode};

/// How many failures without a wait named by the server a command goes
/// again after (so at most `RETRIES + 1` such attempts).
pub const RETRIES: u32 = 3;

/// The first wait when the server names none; it doubles per failure.
pub const BACKOFF_BASE: Duration = Duration::from_secs(1);

/// The longest a command waits to go again, from its first failure: one
/// whose next attempt would come later is given up on, and its failure
/// shows (the person decides).
pub const HOLD_MAX: Duration = Duration::from_secs(30);

/// What kind of command it is, for going again (`kinds.rs` gives each
/// command its kind; a new command must pick one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A mutation the server runs once per idempotency key: sent again,
    /// it gets the first answer.
    Keyed,
    /// A fetch: it changes nothing.
    ReadOnly,
    /// It replaces the whole of something (the channels subscribed to,
    /// the preferences): it goes again only while it is still the latest
    /// of its kind, so a newer one is never undone.
    LatestWins,
    /// It only sets a state (a reaction on or off, pinned, saved, read up
    /// to, a preference, a grant), so the server running it twice ends
    /// where running it once does (owner D11): it goes again as a keyed
    /// one does, while no newer command was asked for the same state
    /// (`kinds::target`).
    SetState,
    /// A mutation the server doesn't dedupe: never sent again by itself.
    NotRetried,
}

/// For which kinds of command a failure goes again by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Again {
    /// None.
    Never,
    /// All but [`Kind::NotRetried`] (the server did nothing).
    Retryable,
    /// [`Kind::Keyed`], [`Kind::ReadOnly`] and [`Kind::SetState`] only
    /// (the server may have done part of it).
    SafeToRepeat,
}

impl Again {
    /// A failure with this rule goes again for a command of `kind`.
    #[must_use]
    pub fn allows(self, kind: Kind) -> bool {
        match self {
            Self::Never => false,
            Self::Retryable => kind != Kind::NotRetried,
            Self::SafeToRepeat => matches!(kind, Kind::Keyed | Kind::ReadOnly | Kind::SetState),
        }
    }
}

/// How a failure shows to the person reading the screen. The words are
/// always the failure's own ([`BackendError::message`]: the server's,
/// safe to show, or the check's); this says what kind of no it is, so a
/// screen picks its heading, its actions and whether it offers Retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// It may work if tried again (the server busy, down or at fault, a
    /// code this build doesn't know, the connection stopped, an answer
    /// not understood): the words, the error id for support, and Retry.
    TryAgain,
    /// Going too fast: for your sends, the countdown
    /// ([`crate::Engine::slow_down`]). As
    /// the answer to a command it means it was given up on (the server's
    /// wait was longer than [`HOLD_MAX`], or it was refused for that
    /// long): the words, and Retry.
    SlowDown,
    /// The person may not (the server's `FORBIDDEN`, or the rights this
    /// device knows): the words; no Retry.
    NotAllowed,
    /// It isn't there (gone, or never was): the words; no Retry.
    NotFound,
    /// What was sent breaks a rule (the server's `INVALID`, or a check
    /// made here): the words beside what was typed, to fix; no Retry.
    Invalid,
    /// It clashes with what is there now (a name taken, done already):
    /// the words; no Retry.
    Conflict,
    /// Sign in again (the server took no session for it, or nobody is
    /// signed in here).
    SignIn,
}

/// Whether `command`, sent and unanswered when the connection dropped,
/// may go again on the next one (the live connection's rule,
/// `Connection::resend_only`): every kind but [`Kind::NotRetried`], which
/// the server doesn't dedupe and may have run (D11), and never a draft's
/// (`kinds::survives_a_drop`).
#[must_use]
pub fn sent_again_after_a_drop(command: &kizuna_client_core::backend::Command) -> bool {
    crate::kinds::survives_a_drop(command)
}

/// Whether `command`, sent while there is no connection, may wait for one
/// (the live connection's rule, `Connection::queue_only`): not a forum's
/// whole list of tags, which is made from what they were and would delete
/// what someone added meanwhile (`forum_tags`), nor a draft's change, which
/// would go over what another device wrote meanwhile (the composer keeps
/// it, and asks what is there first: G97).
#[must_use]
pub fn waits_for_a_connection(command: &kizuna_client_core::backend::Command) -> bool {
    use kizuna_client_core::backend::{Command, ConversationCommand, MessagingCommand};
    !matches!(
        command,
        Command::Conversation(ConversationCommand::SetForumTags { .. })
            | Command::Messaging(MessagingCommand::UpdateDraft(_))
    )
}

/// What the policy says about one failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// For which kinds of command it goes again by itself.
    pub again: Again,
    /// How it shows once it is the answer.
    pub shown: Shown,
}

impl Policy {
    const fn once(shown: Shown) -> Self {
        Self {
            again: Again::Never,
            shown,
        }
    }

    const fn again(again: Again, shown: Shown) -> Self {
        Self { again, shown }
    }
}

/// The policy for `error` (the table above).
#[must_use]
pub fn policy(error: &BackendError) -> Policy {
    match error {
        _ if error.is_unsupported() => Policy::once(Shown::TryAgain),
        BackendError::Api(api) => by_code(api.code),
        BackendError::Refused(refusal) => Policy::once(match refusal {
            Refusal::Invalid(_) => Shown::Invalid,
            Refusal::Forbidden(_) => Shown::NotAllowed,
            Refusal::NotSignedIn => Shown::SignIn,
            Refusal::NotConnected | Refusal::NotResent => Shown::TryAgain,
        }),
        BackendError::NotUnderstood => Policy::once(Shown::TryAgain),
    }
}

/// The policy for the server's `code`. Every code the contract names is
/// matched by name, so a code the contract adds fails to build here until
/// it has a row.
fn by_code(code: ServerCode) -> Policy {
    let ServerCode::Known(code) = code else {
        // A newer server's code, or none: shown, never guessed at.
        return Policy::once(Shown::TryAgain);
    };
    match code {
        ErrorCode::Unauthenticated => Policy::once(Shown::SignIn),
        ErrorCode::Forbidden => Policy::once(Shown::NotAllowed),
        ErrorCode::NotFound => Policy::once(Shown::NotFound),
        ErrorCode::Invalid => Policy::once(Shown::Invalid),
        ErrorCode::Conflict => Policy::once(Shown::Conflict),
        ErrorCode::RateLimited => Policy::again(Again::Retryable, Shown::SlowDown),
        ErrorCode::Unavailable => Policy::again(Again::Retryable, Shown::TryAgain),
        ErrorCode::Internal => Policy::again(Again::SafeToRepeat, Shown::TryAgain),
        // `ServerCode::Known` never holds `Unspecified` (it is
        // `Unknown(0)`); matched by name all the same.
        ErrorCode::Unspecified => Policy::once(Shown::TryAgain),
    }
}

/// The wait the server named with `error`, if it named one.
#[must_use]
pub fn named_wait(error: &BackendError) -> Option<Duration> {
    match error {
        BackendError::Api(api) => api.retry_after,
        BackendError::Refused(_) | BackendError::NotUnderstood => None,
    }
}

/// How long a command of `kind` waits before going again after failing
/// with `error`; `None`: no more, `error` is its answer.
///
/// - `unnamed`: its failures without a wait the server named, this one
///   included (from 1 when this one names none).
/// - `since_first`: how long ago it first failed (zero now).
#[must_use]
pub fn wait(
    error: &BackendError,
    kind: Kind,
    unnamed: u32,
    since_first: Duration,
) -> Option<Duration> {
    if !policy(error).again.allows(kind) {
        return None;
    }
    let wait = match named_wait(error) {
        // Slow mode: the channel takes it then, however long that is.
        Some(named) if error.is_slowed() => return Some(named),
        // Going too fast: its queue paces it. Otherwise a floor.
        Some(named) if error.is_rate_limited() => named,
        Some(named) => named.max(BACKOFF_BASE),
        None if (1..=RETRIES).contains(&unnamed) => backoff(unnamed),
        None => return None,
    };
    (since_first.saturating_add(wait) <= HOLD_MAX).then_some(wait)
}

/// [`BACKOFF_BASE`] doubled for each counted failure after the first, at
/// most [`HOLD_MAX`].
fn backoff(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(16);
    BACKOFF_BASE
        .saturating_mul(1_u32 << doublings)
        .min(HOLD_MAX)
}

#[cfg(test)]
#[path = "retry_tests.rs"]
mod tests;
