//! Rules screening (slice 10.6): whether newcomers agree to a community's
//! rules before they post, where the rules are, and where the person
//! stands.

use crate::backend::{ChannelId, WorkspaceId};

/// A workspace's rules screening as the person sees it
/// (the catalog's `RulesScreening`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RulesScreening {
    pub workspace: WorkspaceId,
    /// Newcomers are asked to agree.
    pub enabled: bool,
    /// Where the rules are: the channel chosen, else one named "rules".
    pub rules_channel: Option<ChannelId>,
    /// The person still has to agree before posting here.
    pub awaiting: bool,
    /// When they agreed (Unix ms).
    pub agreed_at_ms: Option<i64>,
}

/// A change to rules screening (`access.update_rules_screening`; Admins):
/// what is set changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreeningChange {
    pub workspace: WorkspaceId,
    pub enabled: Option<bool>,
    /// `Some(None)`: no chosen channel (the one named "rules", if any).
    pub rules_channel: Option<Option<ChannelId>>,
}

impl ScreeningChange {
    /// A change to `workspace`'s screening that changes nothing yet.
    #[must_use]
    pub fn of(workspace: WorkspaceId) -> Self {
        Self {
            workspace,
            enabled: None,
            rules_channel: None,
        }
    }
}
