//! Mock invites for the join screen (example data, never real).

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
    /// The enrolment link it leads to had already expired (to show "Get a
    /// new link").
    pub enrolment_expired: bool,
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
        enrolment_expired: false,
    }
}

pub const INVITES: [Invite; 4] = [
    invite(
        "8XK2-PQ7M",
        "Design guild",
        "DG",
        "Mei Chen",
        42,
        "in 6 days",
    ),
    Invite {
        enrolment_expired: true,
        ..invite(
            "4LTE-7QWZ",
            "Open source",
            "OS",
            "Noah Williams",
            318,
            "in 2 days",
        )
    },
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
