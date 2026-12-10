//! Moderation (slice 10.4): bans, timeouts and automod's rules.

use kizuna_contract_access::moderation as wire;

use super::limits;
use crate::backend::{PersonId, WorkspaceId};

/// How much of a banned person's recent writing goes with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeleteWindow {
    #[default]
    None,
    Hour,
    Day,
    Week,
}

impl DeleteWindow {
    /// The contract's.
    #[must_use]
    pub fn to_wire(self) -> wire::DeleteWindow {
        match self {
            Self::None => wire::DeleteWindow::None,
            Self::Hour => wire::DeleteWindow::Hour,
            Self::Day => wire::DeleteWindow::Day,
            Self::Week => wire::DeleteWindow::Week,
        }
    }
}

/// How long a timeout lasts (the contract's `TimeoutFor`, the choices
/// offered).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeoutFor {
    Minute,
    FiveMinutes,
    Hour,
    Day,
    Week,
}

impl TimeoutFor {
    /// The contract's.
    #[must_use]
    pub fn to_wire(self) -> wire::TimeoutFor {
        match self {
            Self::Minute => wire::TimeoutFor::Minute,
            Self::FiveMinutes => wire::TimeoutFor::FiveMinutes,
            Self::Hour => wire::TimeoutFor::Hour,
            Self::Day => wire::TimeoutFor::Day,
            Self::Week => wire::TimeoutFor::Week,
        }
    }

    /// How long, in ms.
    #[must_use]
    pub fn ms(self) -> i64 {
        wire::timeout_ms(self.to_wire()).unwrap_or(0)
    }
}

/// A ban (the catalog's `Ban`): in force until lifted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ban {
    pub workspace: WorkspaceId,
    pub person: PersonId,
    pub reason: String,
    /// `None` when they weren't banned (unbanning someone who wasn't).
    pub banned_by: Option<PersonId>,
    /// Unix ms; 0 when they weren't banned.
    pub banned_at_ms: i64,
    /// Unix ms; `None`: in force.
    pub lifted_at_ms: Option<i64>,
    /// Who they are, for the bans list (filled in its pages).
    pub username: String,
    pub display_name: String,
    /// Their messages the ban deleted.
    pub deleted_messages: u32,
}

/// A page of a workspace's bans in force, newest first, and its timeouts
/// in force (`access.fetch_bans`; the moderation screen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bans {
    pub workspace: WorkspaceId,
    pub bans: Vec<Ban>,
    /// More past this page.
    pub more: bool,
    /// Bans in force, in all.
    pub total: u32,
    pub timeouts: Vec<Timeout>,
}

impl Bans {
    /// The next page's query, if there is one: after this page's last.
    #[must_use]
    pub fn next(&self, limit: u32) -> Option<BansQuery> {
        let last = self.bans.last().filter(|_| self.more)?;
        Some(BansQuery {
            workspace: self.workspace,
            before: Some((last.banned_at_ms, last.person)),
            limit,
        })
    }
}

/// A page of bans to fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BansQuery {
    pub workspace: WorkspaceId,
    /// After this (banned at, person): the last page's last; `None`: the
    /// newest.
    pub before: Option<(i64, PersonId)>,
    /// 0: the server's default ([`limits::BANS_PAGE_DEFAULT`]).
    pub limit: u32,
}

impl BansQuery {
    /// `workspace`'s newest bans.
    #[must_use]
    pub fn first(workspace: WorkspaceId) -> Self {
        Self {
            workspace,
            before: None,
            limit: 0,
        }
    }
}

/// A timeout (the catalog's `Timeout`): they can look and read, nothing
/// else, until it ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timeout {
    pub workspace: WorkspaceId,
    pub person: PersonId,
    /// Unix ms; `None`: ended (or none to end).
    pub until_ms: Option<i64>,
    pub reason: String,
    pub set_by: Option<PersonId>,
}

/// A workspace's automod rules (the catalog's `AutomodRules`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomodRules {
    pub workspace: WorkspaceId,
    /// New members' messages with links are refused.
    pub block_links_from_new_members: bool,
    /// How long a member is new.
    pub new_member_minutes: u32,
    pub word_filter_enabled: bool,
    /// Held for review when the filter is on: lowercase, each once.
    pub words: Vec<String>,
}

/// A change to automod's rules (`access.update_automod`): what is set
/// changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomodChange {
    pub workspace: WorkspaceId,
    pub block_links_from_new_members: Option<bool>,
    pub new_member_minutes: Option<u32>,
    pub word_filter_enabled: Option<bool>,
    /// The whole word list (`Some(vec![])` empties it).
    pub words: Option<Vec<String>>,
}

impl AutomodChange {
    /// A change to `workspace`'s rules that changes nothing yet.
    #[must_use]
    pub fn of(workspace: WorkspaceId) -> Self {
        Self {
            workspace,
            block_links_from_new_members: None,
            new_member_minutes: None,
            word_filter_enabled: None,
            words: None,
        }
    }

    /// Checked by the contract's rules, in the server's order (the words,
    /// then how long a member is new).
    ///
    /// # Errors
    /// The first that breaks its rule, in the server's words.
    pub fn check(&self) -> Result<(), &'static str> {
        if let Some(words) = &self.words {
            limits::checked_words(words)?;
        }
        match self.new_member_minutes {
            Some(m) if m == 0 || m > limits::NEW_MEMBER_MINUTES_MAX => {
                Err(limits::BAD_NEW_MEMBER_MINUTES)
            }
            _ => Ok(()),
        }
    }
}
