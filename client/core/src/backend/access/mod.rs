//! Access (C20; slices 4.1, 5.2, 10.1–10.6): a workspace's roles and what
//! each may do (`roles`), a channel's access list and mutes (`channels`),
//! bans, timeouts and automod (`moderation`), what the person may do and
//! why not (`permissions`), and rules screening (`screening`). Zanzibar's
//! way (ADR 028): roles are groups; a channel says who sees, posts and
//! manages it; there are no overwrites. The contract owns each rule and
//! each word; these are the shapes the app keeps, with the checks a form
//! makes before sending (the server's own, in its order; who may is the
//! server's to say).

mod channels;
mod moderation;
mod permissions;
mod roles;
mod screening;
#[cfg(test)]
mod tests;

pub use self::channels::{
    AccessLevel, ChannelAccess, ChannelAccessChange, ChannelAccessEntry, ChannelMute, MuteFor,
};
pub use self::moderation::{
    AutomodChange, AutomodRules, Ban, Bans, BansQuery, DeleteWindow, Timeout, TimeoutFor,
};
pub use self::permissions::{
    Allowed, Because, CAPABILITIES, CHANNEL_PERMISSIONS, ChannelPermissions, Denied,
    EffectivePermissions,
};
pub use self::roles::{
    HeldRole, MemberRoles, Role, RoleChange, RoleDeleted, RoleDraft, Roles, WorkspaceGrant,
    check_held, check_order, top_role,
};
pub use self::screening::{RulesScreening, ScreeningChange};
use super::{PersonId, RoleId};

/// Limits and the server's words for access's commands, for forms to check
/// before sending and to show what the server would.
pub mod limits {
    pub use kizuna_contract_access::channel_access::{
        BAD_DURATION as BAD_MUTE_DURATION, MUTE_ABOVE, NO_MUTE, NO_SEE_ACCESS,
    };
    pub use kizuna_contract_access::moderation::{
        BAD_CURSOR, BAD_DURATION as BAD_TIMEOUT_DURATION, BAD_NEW_MEMBER_MINUTES, BAD_WORDS,
        BAN_DELETES_MAX, NEW_MEMBER_MINUTES_DEFAULT, NEW_MEMBER_MINUTES_MAX, NO_AUTOMOD, NO_BAN,
        NO_LINKS_YET, NO_TIMEOUT, NOT_BANNED, REASON_MAX, REASON_TOO_LONG, SANCTION_ABOVE,
        TIMED_OUT, WORD_MAX, WORDS_MAX, checked_words, has_link,
    };
    pub use kizuna_contract_access::roles::{
        BAD_COLOUR, BAD_HELD, BAD_ORDER, BAD_ROLE_NAME, BAD_UNTIL, BASE_ROLE_FIXED, HELD_MAX,
        NO_MANAGE_ROLES, NO_ROLE_OF_YOUR_OWN, NO_SUCH_ROLE, NOT_A_MEMBER_THERE, NOT_YOURS_TO_SHARE,
        OWNER_POSITION, PERSON_ABOVE, ROLE_ABOVE, ROLE_NAME_MAX, ROLE_OR_PERSON, ROLES_MAX,
        TOO_MANY_ROLES, UNKNOWN_CAPABILITY, UNTIL_MAX_DAYS, UNTIL_MAX_MS, colour, role_name, until,
    };
    pub use kizuna_contract_access::screening::{
        AGREE_BEFORE_DM, AGREE_FIRST, BAD_RULES_CHANNEL, NO_SCREENING, RULES_CHANNEL_NAME,
    };
    pub use kizuna_contract_access::{
        ACCESS_ABOVE, NO_MANAGE_CHANNEL, NOT_A_MEMBER, NOT_THEIR_WORKSPACE, PERSON_OR_ROLE,
    };
    /// A bans page when none is asked for, and the most at once (the
    /// server's).
    pub const BANS_PAGE_DEFAULT: u32 = 50;
    pub const BANS_PAGE_MAX: u32 = 100;
}

/// Whom a grant or a channel's access is for: a role (everyone holding it)
/// or one person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Subject {
    Role(RoleId),
    Person(PersonId),
}

impl Subject {
    /// The role, if it is one.
    #[must_use]
    pub fn role(self) -> Option<RoleId> {
        match self {
            Self::Role(role) => Some(role),
            Self::Person(_) => None,
        }
    }

    /// The person, if it is one.
    #[must_use]
    pub fn person(self) -> Option<PersonId> {
        match self {
            Self::Person(person) => Some(person),
            Self::Role(_) => None,
        }
    }
}

/// An end the wire spells as 0 for "none": `None` then.
#[must_use]
pub fn ends(ms: i64) -> Option<i64> {
    (ms != 0).then_some(ms)
}

/// A reason as the server keeps it: trimmed, at most
/// [`limits::REASON_MAX`] characters (mutes, bans and timeouts).
///
/// # Errors
/// [`limits::REASON_TOO_LONG`].
pub fn reason(raw: &str) -> Result<&str, &'static str> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > limits::REASON_MAX {
        Err(limits::REASON_TOO_LONG)
    } else {
        Ok(trimmed)
    }
}
