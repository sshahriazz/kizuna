//! Join by invite (catalog slices 3.2 and 4.2; `directory.preview_invite`, then
//! `directory.accept_invite`): an invite link or code, a preview of the workspace before
//! joining, then Accept invite. Signed out, accepting asks for an account first (sign in, or
//! create one: the browser flow), and the invite is accepted once signed in: someone with no
//! account goes from the link to the workspace in one flow (4.2's check).
//!
//! [`JoinInvite`] is the screen's own state: the host asks the server for the preview of the
//! code [`JoinInvite::look_up`] gives (no session needed:
//! `kizuna_session::Session::preview_invite`), hands back the answer ([`JoinInvite::found`]),
//! and sends the join [`JoinInvite::accept`] gives. The join itself is S12's [`JoinForm`].

use kizuna_client_core::backend::invites::{
    InviteErrorCode, InvitePreview, Parsed, display_code, parse, time_left,
};
use kizuna_client_core::backend::{BackendError, CommandId, Reply, WorkspaceId};
use kizuna_client_core::invite_preview::PreviewFailure;
use kizuna_client_engine::{Intent, Outcome};

use crate::workspaces::{Failure, JoinForm};

/// The headline while typing (v1's).
pub const ENTER_TITLE: &str = "Join with an invite";
/// The sentence under it (v1's).
pub const ENTER_INTRO: &str = "Paste the invite link someone sent you, or type its code.";
/// The headline over a preview (v1's).
pub const PREVIEW_TITLE: &str = "You're invited";
/// The headline when joining needs an account (v1's).
pub const ACCOUNT_TITLE: &str = "Sign in to join";
/// The field (S12's words).
pub const FIELD: &str = crate::workspaces::create::CODE;
/// Look the invite up (v1's).
pub const CONTINUE: &str = "Continue";
/// Said while the server looks it up (v1's).
pub const LOOKING_UP: &str = "Looking up the invite…";
/// Join (v1's).
pub const ACCEPT: &str = "Accept invite";
/// A step back (v1's).
pub const NOT_NOW: &str = "Not now";
/// Signed out, before the account step (v1's).
pub const HAVE_ACCOUNT: &str = "Already have an account?";
/// Then you're in (v1's).
pub const THEN_IN: &str =
    "Then you're in: the invite is accepted when your browser sends you back.";

/// "To Tea Circle on chat.example.org." (v1's).
#[must_use]
pub fn preview_intro(workspace: &str, server: &str) -> String {
    format!("To {workspace} on {server}.")
}

/// "Tea Circle is one step away." (v1's).
#[must_use]
pub fn account_intro(workspace: &str) -> String {
    format!("{workspace} is one step away.")
}

/// Why an account is needed, and where (v1's; no identity server's name, owner decision).
#[must_use]
pub fn account_about(host: &str) -> String {
    format!(
        "To join, sign in at {host} in your browser, or create an account there with a \
         passkey or password. Kizuna never sees your password."
    )
}

/// "Invite to Tea Circle from Ada.", said as the preview shows (v1's).
#[must_use]
pub fn shown(card: &InviteCard) -> String {
    format!("Invite to {} from {}.", card.workspace, card.inviter)
}

/// "Joining Tea Circle…" (v1's).
#[must_use]
pub fn joining(workspace: &str) -> String {
    format!("Joining {workspace}…")
}

/// An invite as the screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteCard {
    /// Canonical: what accepting sends.
    pub code: String,
    /// `8XK2-PQ7M-4D9R`, as people read it.
    pub shown_code: String,
    pub workspace: String,
    /// "Team" or "Community".
    pub kind: &'static str,
    pub inviter: String,
    /// "Invited by Ada".
    pub from: String,
    /// "42 members · Invite expires in 6 days".
    pub facts: String,
    /// The workspace's icon colour, as its tile shows it (0 to the
    /// contract's `ICON_COLOURS` - 1); `None`: the default.
    pub icon_colour: Option<u32>,
}

impl InviteCard {
    /// The server's preview, `now_ms` being now (Unix ms; the host's clock).
    #[must_use]
    pub fn of(preview: &InvitePreview, now_ms: i64) -> Self {
        let members = match preview.member_count {
            1 => "1 member".to_owned(),
            n => format!("{n} members"),
        };
        let expires = match preview.expires_at_ms {
            None => "Never expires".to_owned(),
            Some(at) => {
                let when =
                    time_left(at, now_ms).map_or_else(|| "now".to_owned(), |t| format!("in {t}"));
                format!("Invite expires {when}")
            }
        };
        let kind = if preview.workspace_kind == "community" {
            "Community"
        } else {
            "Team"
        };
        Self {
            code: preview.code.clone(),
            shown_code: display_code(&preview.code),
            workspace: preview.workspace_name.clone(),
            kind,
            inviter: preview.inviter.clone(),
            from: format!("Invited by {}", preview.inviter),
            facts: format!("{members} · {expires}"),
            icon_colour: preview.icon_colour,
        }
    }
}

/// Where joining is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JoinPhase {
    /// Typing the link or code.
    #[default]
    Enter,
    /// Looking at the invite.
    Preview,
    /// Accepted while signed out: sign in or create an account first.
    Account,
}

/// What Accept invite does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accept {
    /// Signed in: send this.
    Send(Intent),
    /// Signed out: an account first.
    NeedsAccount,
    /// Nothing to accept, or a join already on its way.
    Nothing,
}

/// The join screen's state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JoinInvite {
    phase: JoinPhase,
    /// The code the server is looking up.
    looking_up: Option<String>,
    card: Option<InviteCard>,
    /// The join, as S12's create page sends it.
    join: JoinForm,
    /// Beside the field (a wrong or unusable invite) or under the buttons (Try again).
    pub error: Option<Failure>,
}

impl JoinInvite {
    /// Joining `card`, already looked up (an invite accepted before signing in).
    #[must_use]
    pub fn with(card: InviteCard) -> Self {
        Self {
            phase: JoinPhase::Preview,
            card: Some(card),
            ..Self::default()
        }
    }

    #[must_use]
    pub const fn phase(&self) -> JoinPhase {
        self.phase
    }

    #[must_use]
    pub const fn card(&self) -> Option<&InviteCard> {
        self.card.as_ref()
    }

    /// The server is looking the invite up.
    #[must_use]
    pub const fn is_looking_up(&self) -> bool {
        self.looking_up.is_some()
    }

    /// The join is on its way.
    #[must_use]
    pub const fn is_joining(&self) -> bool {
        self.join.is_joining()
    }

    /// `raw` typed so far: what is wrong with it whatever comes next.
    #[must_use]
    pub fn check(raw: &str) -> Option<&'static str> {
        JoinForm::check(raw)
    }

    /// Continue with `raw` typed: the code to look up, or what is missing (beside the field).
    /// The same code twice while it is looked up asks once.
    pub fn look_up(&mut self, raw: &str) -> Option<String> {
        match parse(raw) {
            Parsed::Code(code) => {
                self.error = None;
                if self.looking_up.as_deref() == Some(code.as_str()) {
                    return None;
                }
                self.looking_up = Some(code.clone());
                Some(code)
            }
            Parsed::Incomplete(why) | Parsed::Wrong(why) => {
                self.error = Some(Failure::invalid(why));
                None
            }
        }
    }

    /// The server's answer about `code`, `raw` now being typed and `now_ms` now. True when
    /// it changed what shows; an answer for a code no longer typed (or not asked) is dropped.
    pub fn found(
        &mut self,
        code: &str,
        answer: Result<InvitePreview, PreviewFailure>,
        raw: &str,
        now_ms: i64,
    ) -> bool {
        if self.looking_up.as_deref() != Some(code) {
            return false;
        }
        self.looking_up = None;
        if parse(raw) != Parsed::Code(code.to_owned()) || self.phase != JoinPhase::Enter {
            return true;
        }
        match answer {
            Ok(preview) => match preview.problem {
                Some(problem) => {
                    self.error = Some(Failure::invalid(&problem.message(&preview.inviter)));
                }
                None => {
                    self.error = None;
                    self.card = Some(InviteCard::of(&preview, now_ms));
                    self.phase = JoinPhase::Preview;
                }
            },
            Err(failure) => self.error = Some(preview_failure(failure)),
        }
        true
    }

    /// Accept invite, `signed_in` or not.
    pub fn accept(&mut self, signed_in: bool) -> Accept {
        let Some(card) = &self.card else {
            return Accept::Nothing;
        };
        if !signed_in {
            self.error = None;
            self.phase = JoinPhase::Account;
            return Accept::NeedsAccount;
        }
        self.phase = JoinPhase::Preview;
        match self.join.join(&card.code) {
            Some(intent) => {
                self.error = None;
                Accept::Send(intent)
            }
            None => {
                self.error = self.join.error.clone();
                Accept::Nothing
            }
        }
    }

    /// The join went (or was refused).
    pub fn sent(&mut self, outcome: &Outcome) {
        self.join.sent(outcome);
        self.error = self.join.error.clone();
    }

    /// Whether command `id` is the join on its way.
    #[must_use]
    pub fn waits_for(&self, id: CommandId) -> bool {
        self.join.waits_for(id)
    }

    /// Command `id` answered: the workspace joined (to open) and its name; else `None`, and a
    /// failure shows.
    pub fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<(WorkspaceId, String)> {
        let joined = self.join.answered(id, result);
        if joined.is_none() {
            self.error = self.join.error.clone();
        }
        joined
    }

    /// Not now (or Esc): a step back. False when there is none (the host goes back instead).
    pub fn back(&mut self) -> bool {
        if self.join.is_joining() {
            return true;
        }
        let refused = self.error.take().is_some_and(|e| !e.retry);
        match self.phase {
            JoinPhase::Enter => false,
            // Refused (banned, used up meanwhile): nothing left to do with it, so out at once
            // (G133), not back to the field first.
            JoinPhase::Preview if refused => {
                self.phase = JoinPhase::Enter;
                self.card = None;
                false
            }
            JoinPhase::Preview => {
                self.phase = JoinPhase::Enter;
                self.card = None;
                true
            }
            JoinPhase::Account => {
                self.phase = JoinPhase::Preview;
                true
            }
        }
    }
}

impl JoinInvite {
    /// An invite link opened from outside for another server (G78): said under the field,
    /// nothing looked up.
    pub fn elsewhere(&mut self, text: String) {
        self.phase = JoinPhase::Enter;
        self.card = None;
        self.looking_up = None;
        self.error = Some(Failure {
            text,
            retry: false,
            invalid: false,
        });
    }
}

/// No preview: why, beside the field unless trying again may help.
fn preview_failure(failure: PreviewFailure) -> Failure {
    match failure.code {
        Some(InviteErrorCode::Invalid | InviteErrorCode::Unknown) => {
            Failure::invalid(&failure.message)
        }
        Some(InviteErrorCode::RateLimited | InviteErrorCode::Unavailable) | None => Failure {
            text: failure.message,
            retry: true,
            invalid: false,
        },
    }
}
