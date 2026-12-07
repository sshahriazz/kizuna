//! Rules screening (slice 10.6): the payloads of
//! `proto/kizuna/access/v1/screening.proto` (the op table is there) and
//! the words for its refusals.

pub use super::generated::{
    AgreeToRules, FetchRulesScreening, RulesScreening, UpdateRulesScreening,
};

/// `Command.type`: [`FetchRulesScreening`] → [`RulesScreening`].
pub const FETCH_RULES_SCREENING: &str = "access.fetch_rules_screening";
/// `Command.type`: [`UpdateRulesScreening`] → [`RulesScreening`].
pub const UPDATE_RULES_SCREENING: &str = "access.update_rules_screening";
/// `Command.type`: [`AgreeToRules`] → [`RulesScreening`].
pub const AGREE_TO_RULES: &str = "access.agree_to_rules";

/// `Event.type`: [`RulesScreening`], to the caller's other sessions.
pub const RULES_SCREENING_UPDATED: &str = "access.rules_screening_updated";

/// [`RulesScreening`] as the reply's `Any`.
pub const RULES_SCREENING_TYPE: &str = "type.googleapis.com/kizuna.access.v1.RulesScreening";

/// The channel named this holds the rules unless another is chosen.
pub const RULES_CHANNEL_NAME: &str = "rules";

/// Changing the setting without manage_workspace.
pub const NO_SCREENING: &str = "Only admins can change rules screening.";
/// A rules channel that isn't the workspace's, or that not everyone there
/// can see.
pub const BAD_RULES_CHANNEL: &str = "Choose a channel of this workspace that everyone can see.";
/// Posting before agreeing.
pub const AGREE_FIRST: &str = "Read and agree to the rules before you post here.";
/// Opening a DM with someone shared only through workspaces where the
/// caller hasn't agreed to the rules yet.
pub const AGREE_BEFORE_DM: &str = "Agree to the community's rules before you message its members.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Message as _;

    #[test]
    fn screening_round_trips() {
        let s = RulesScreening {
            workspace_id: vec![1; 16],
            enabled: true,
            rules_channel_id: vec![2; 16],
            awaiting: true,
            agreed_at_ms: 0,
        };
        assert_eq!(
            RulesScreening::decode(s.encode_to_vec().as_slice()).unwrap(),
            s
        );
        let none = UpdateRulesScreening::default();
        assert!(none.enabled.is_none() && none.rules_channel_id.is_none());
        assert!(AGREE_FIRST.ends_with('.') && NO_SCREENING.ends_with('.'));
    }
}
