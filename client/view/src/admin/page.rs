//! The side navigation's pages (the sample's `admin.*` screens, docs/design/screen-inventory.md
//! "Settings: workspace"): their order, groups, titles and intros, and which aren't built yet.

use super::words as w;

/// A workspace settings page, in the side navigation's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Overview,
    Roles,
    ChannelAccess,
    Members,
    Invites,
    Moderation,
    Screening,
    AuditLog,
    Retention,
    LegalHolds,
    Ediscovery,
    Integrations,
    Agents,
}

/// The side navigation's groups, each with its pages, in order (the sample's).
pub const GROUPS: [(&str, &[Page]); 4] = [
    (
        w::GROUP_WORKSPACE,
        &[
            Page::Overview,
            Page::Roles,
            Page::ChannelAccess,
            Page::Members,
            Page::Invites,
        ],
    ),
    (
        w::GROUP_SAFETY,
        &[Page::Moderation, Page::Screening, Page::AuditLog],
    ),
    (
        w::GROUP_COMPLIANCE,
        &[Page::Retention, Page::LegalHolds, Page::Ediscovery],
    ),
    (w::GROUP_APPS, &[Page::Integrations, Page::Agents]),
];

impl Page {
    /// Every page, in order.
    pub const ALL: [Self; 13] = [
        Self::Overview,
        Self::Roles,
        Self::ChannelAccess,
        Self::Members,
        Self::Invites,
        Self::Moderation,
        Self::Screening,
        Self::AuditLog,
        Self::Retention,
        Self::LegalHolds,
        Self::Ediscovery,
        Self::Integrations,
        Self::Agents,
    ];

    /// Its title: the nav row's label and the page's heading.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Overview => w::OVERVIEW,
            Self::Roles => w::ROLES,
            Self::ChannelAccess => w::CHANNEL_ACCESS,
            Self::Members => w::MEMBERS,
            Self::Invites => w::INVITES,
            Self::Moderation => w::MODERATION,
            Self::Screening => w::SCREENING,
            Self::AuditLog => w::AUDIT_LOG,
            Self::Retention => w::RETENTION,
            Self::LegalHolds => w::LEGAL_HOLDS,
            Self::Ediscovery => w::EDISCOVERY,
            Self::Integrations => w::INTEGRATIONS,
            Self::Agents => w::AGENTS,
        }
    }

    /// The line under its heading.
    #[must_use]
    pub const fn intro(self) -> &'static str {
        match self {
            Self::Overview => w::OVERVIEW_INTRO,
            Self::Roles => w::ROLES_INTRO,
            Self::ChannelAccess => w::CHANNEL_ACCESS_INTRO,
            Self::Members => w::MEMBERS_INTRO,
            Self::Invites => w::INVITES_INTRO,
            Self::Moderation => w::MODERATION_INTRO,
            Self::Screening => w::SCREENING_INTRO,
            Self::AuditLog => w::AUDIT_LOG_INTRO,
            Self::Retention => w::RETENTION_INTRO,
            Self::LegalHolds => w::LEGAL_HOLDS_INTRO,
            Self::Ediscovery => w::EDISCOVERY_INTRO,
            Self::Integrations => w::INTEGRATIONS_INTRO,
            Self::Agents => w::AGENTS_INTRO,
        }
    }

    /// What a page not built yet will do (said in place, its controls disabled: docs/04 §9.8);
    /// `None` for a built one.
    #[must_use]
    pub const fn soon(self) -> Option<&'static str> {
        match self {
            Self::Retention => Some(w::RETENTION_SOON),
            Self::LegalHolds => Some(w::LEGAL_HOLDS_SOON),
            Self::Ediscovery => Some(w::EDISCOVERY_SOON),
            Self::Integrations => Some(w::INTEGRATIONS_SOON),
            Self::Agents => Some(w::AGENTS_SOON),
            _ => None,
        }
    }

    /// Its id, for element ids and tests ("roles").
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Roles => "roles",
            Self::ChannelAccess => "channel-access",
            Self::Members => "members",
            Self::Invites => "invites",
            Self::Moderation => "moderation",
            Self::Screening => "screening",
            Self::AuditLog => "audit-log",
            Self::Retention => "retention",
            Self::LegalHolds => "legal-holds",
            Self::Ediscovery => "ediscovery",
            Self::Integrations => "integrations",
            Self::Agents => "agents",
        }
    }

    /// Where it is in [`Page::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|p| *p == self)
            .unwrap_or_default()
    }
}
