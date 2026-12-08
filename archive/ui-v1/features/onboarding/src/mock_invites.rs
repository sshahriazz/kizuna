//! Mock invites for the join screen, and the mock username step's names
//! (example data, never real).

/// What the mock server proposes as a new account's username.
pub const PROPOSED_USERNAME: &str = "ada";

/// Usernames someone already has (mock): choosing one says it's taken.
pub const TAKEN_USERNAMES: [&str; 3] = ["mei.chen", "sam", "kenji"];

/// Why an invite can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InviteProblem {
    /// Past its expiry (when, in words).
    Expired(&'static str),
    /// Used as many times as it allows.
    UsedUp,
}

/// An invite someone sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invite {
    /// `XXXX-XXXX`.
    pub code: &'static str,
    pub workspace: &'static str,
    pub initials: &'static str,
    pub inviter: &'static str,
    pub members: u32,
    /// "in 6 days".
    pub expires: &'static str,
    pub problem: Option<InviteProblem>,
}

const fn invite(
    code: &'static str,
    workspace: &'static str,
    initials: &'static str,
    inviter: &'static str,
    members: u32,
    expires: &'static str,
) -> Invite {
    Invite {
        code,
        workspace,
        initials,
        inviter,
        members,
        expires,
        problem: None,
    }
}

pub const INVITES: [Invite; 3] = [
    invite(
        "8XK2-PQ7M",
        "Design guild",
        "DG",
        "Mei Chen",
        42,
        "in 6 days",
    ),
    Invite {
        problem: Some(InviteProblem::Expired("on 1 December")),
        ..invite("3RTY-EXPD", "Book club", "BC", "Ada Okafor", 12, "")
    },
    Invite {
        problem: Some(InviteProblem::UsedUp),
        ..invite("7FUL-LUSD", "Kizuna", "K", "Ada Okafor", 1400, "in 3 days")
    },
];

/// The invite with `code` (`XXXX-XXXX`, upper case).
#[must_use]
pub fn find(code: &str) -> Option<&'static Invite> {
    INVITES.iter().find(|i| i.code == code)
}
