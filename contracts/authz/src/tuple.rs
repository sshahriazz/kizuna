//! The relationships kizuna writes to SpiceDB, one constructor per kind of
//! fact. The access module's outbox rows, the reconcile's "what Postgres
//! says" and the tests all build them here, so the names can't drift from
//! the schema (`schema.zed`).

use crate::{Capability, Rule};

/// Object types (`definition`s in the schema).
pub const USER: &str = "user";
pub const WORKSPACE: &str = "workspace";
pub const ROLE: &str = "role";
pub const CHANNEL: &str = "channel";

/// `name` as one of the object types above (rows and SpiceDB answers come
/// back as text).
#[must_use]
pub fn object_type(name: &str) -> Option<&'static str> {
    [USER, WORKSPACE, ROLE, CHANNEL]
        .into_iter()
        .find(|t| *t == name)
}

/// A subject relation kizuna writes: `Some(None)` for none (empty),
/// `Some(Some("member"))` for `role:<id>#member` and `workspace:<id>#member`,
/// `None` for anything kizuna doesn't write.
#[must_use]
pub fn subject_relation(name: &str) -> Option<Option<&'static str>> {
    match name {
        "" => Some(None),
        "member" => Some(Some("member")),
        _ => None,
    }
}

/// One relationship: `resource#relation@subject[#subject_relation]`,
/// possibly until a time.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tuple {
    pub resource_type: &'static str,
    pub resource_id: String,
    pub relation: String,
    pub subject_type: &'static str,
    pub subject_id: String,
    pub subject_relation: Option<&'static str>,
    /// Unix milliseconds; `None` for relationships that don't end.
    pub expires_at_ms: Option<i64>,
}

/// Who a grant or an access entry is for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Subject {
    /// One person.
    User(String),
    /// Whoever holds a role (`role:<id>#member`).
    Role(String),
}

impl Subject {
    fn parts(&self) -> (&'static str, &str, Option<&'static str>) {
        match self {
            Self::User(u) => (USER, u, None),
            Self::Role(r) => (ROLE, r, Some("member")),
        }
    }
}

impl Tuple {
    fn new(
        resource: (&'static str, &str),
        relation: impl Into<String>,
        subject: (&'static str, &str, Option<&'static str>),
    ) -> Self {
        Self {
            resource_type: resource.0,
            resource_id: resource.1.to_owned(),
            relation: relation.into(),
            subject_type: subject.0,
            subject_id: subject.1.to_owned(),
            subject_relation: subject.2,
            expires_at_ms: None,
        }
    }

    /// A relationship from its parts, as stored (`None` if a type or the
    /// subject relation isn't one kizuna writes).
    #[must_use]
    pub fn from_parts(
        resource: (&str, &str),
        relation: &str,
        subject: (&str, &str, &str),
        expires_at_ms: Option<i64>,
    ) -> Option<Self> {
        Some(Self {
            resource_type: object_type(resource.0)?,
            resource_id: resource.1.to_owned(),
            relation: relation.to_owned(),
            subject_type: object_type(subject.0)?,
            subject_id: subject.1.to_owned(),
            subject_relation: subject_relation(subject.2)?,
            expires_at_ms,
        })
    }

    /// The same relationship until `until_ms` (`None`: for good).
    #[must_use]
    pub fn until(mut self, until_ms: Option<i64>) -> Self {
        self.expires_at_ms = until_ms;
        self
    }

    /// What identifies it in SpiceDB (everything but when it ends).
    #[must_use]
    pub fn key(&self) -> (&str, &str, &str, &str, &str, Option<&str>) {
        (
            self.resource_type,
            &self.resource_id,
            &self.relation,
            self.subject_type,
            &self.subject_id,
            self.subject_relation,
        )
    }
}

impl std::fmt::Display for Tuple {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}#{}@{}:{}",
            self.resource_type, self.resource_id, self.relation, self.subject_type, self.subject_id
        )?;
        if let Some(r) = self.subject_relation {
            write!(f, "#{r}")?;
        }
        if let Some(until) = self.expires_at_ms {
            write!(f, " until {until}")?;
        }
        Ok(())
    }
}

// ── Workspace ─────────────────────────────────────────────────────────────

/// `user` owns `workspace`: it can do everything there.
#[must_use]
pub fn owner(workspace: &str, user: &str) -> Tuple {
    Tuple::new((WORKSPACE, workspace), "owner", (USER, user, None))
}

/// `user` is a member of `workspace` (directory.members, active).
#[must_use]
pub fn member(workspace: &str, user: &str) -> Tuple {
    Tuple::new((WORKSPACE, workspace), "member", (USER, user, None))
}

/// `user` is banned from `workspace` (access.bans, in force).
#[must_use]
pub fn banned(workspace: &str, user: &str) -> Tuple {
    Tuple::new((WORKSPACE, workspace), "banned", (USER, user, None))
}

/// `user` is timed out in `workspace` until `until_ms` (access.timeouts).
#[must_use]
pub fn timed_out(workspace: &str, user: &str, until_ms: i64) -> Tuple {
    Tuple::new((WORKSPACE, workspace), "timed_out", (USER, user, None)).until(Some(until_ms))
}

/// `user` hasn't agreed to `workspace`'s rules yet (access.rules_agreements,
/// 10.6).
#[must_use]
pub fn awaiting_rules(workspace: &str, user: &str) -> Tuple {
    Tuple::new((WORKSPACE, workspace), "awaiting_rules", (USER, user, None))
}

/// `subject` may do `capability` in `workspace` (access.workspace_grants).
#[must_use]
pub fn grant(workspace: &str, capability: Capability, subject: &Subject) -> Tuple {
    Tuple::new(
        (WORKSPACE, workspace),
        capability.relation(),
        subject.parts(),
    )
}

// ── Roles ─────────────────────────────────────────────────────────────────

/// `user` holds `role` (access.member_roles).
#[must_use]
pub fn role_member(role: &str, user: &str) -> Tuple {
    Tuple::new((ROLE, role), "member", (USER, user, None))
}

/// Every member of `workspace` holds its base role `role` ("Member").
#[must_use]
pub fn base_role(role: &str, workspace: &str) -> Tuple {
    Tuple::new(
        (ROLE, role),
        "member",
        (WORKSPACE, workspace, Some("member")),
    )
}

// ── Channels ──────────────────────────────────────────────────────────────

/// `channel` is in `workspace`.
#[must_use]
pub fn channel_workspace(channel: &str, workspace: &str) -> Tuple {
    Tuple::new(
        (CHANNEL, channel),
        "workspace",
        (WORKSPACE, workspace, None),
    )
}

/// `thread` is a thread of `parent`: it has the parent's permissions.
#[must_use]
pub fn thread_parent(thread: &str, parent: &str) -> Tuple {
    Tuple::new((CHANNEL, thread), "parent", (CHANNEL, parent, None))
}

/// `user` is in the DM or group DM `channel`.
#[must_use]
pub fn participant(channel: &str, user: &str) -> Tuple {
    Tuple::new((CHANNEL, channel), "participant", (USER, user, None))
}

/// `subject` is a `rule` of `channel` (access.channel_access): it can see,
/// post in or manage it.
#[must_use]
pub fn access(channel: &str, rule: Rule, subject: &Subject) -> Tuple {
    Tuple::new((CHANNEL, channel), rule.name(), subject.parts())
}

/// `user` is muted in `channel` until `until_ms` (access.channel_mutes).
#[must_use]
pub fn muted(channel: &str, user: &str, until_ms: i64) -> Tuple {
    Tuple::new((CHANNEL, channel), "muted", (USER, user, None)).until(Some(until_ms))
}
