//! The newcomer's rules step (G26; catalog slice 10.6, `access.agree_to_rules`): once a
//! workspace's admins turn rules screening on, someone who joins can't post there (the server
//! answers `AGREE_FIRST`) until they agree. Where the composer would be, while they still have
//! to: what is asked ("Read the rules in #rules, then agree to them to post in Tea Circle."),
//! Open #rules (unless that is the channel open), and Agree to the rules. Agreeing waits for
//! the server; then the composer is back and "You can post in Tea Circle now." is said. A
//! failure shows under the buttons, with Try again when it may help.
//!
//! The host asks for the screening as a workspace opens ([`RulesStep::fetch`]); the access
//! store keeps it and hears it change (`access.rules_screening_updated`).
//!
//! - **Topics:** [`Topic::Access`] (the screening), [`Topic::Channels`] (the rules channel's
//!   name), [`Topic::Workspaces`] (the workspace's name).
//!
//! **Not in docs/04 yet** (the copy pass): every line here.

use kizuna_client_core::backend::access::limits::{AGREE_FIRST, RULES_CHANNEL_NAME};
use kizuna_client_core::backend::messaging::limits::CANNOT_REACT;
use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, Reply, RulesScreening, WorkspaceId,
};
use kizuna_client_engine::{AccessIntent, Engine, Intent, Outcome, Topic};

use crate::ViewModel;
use crate::workspaces::Failure;
use crate::workspaces::failure::sent;

/// The step's heading.
pub const TITLE: &str = "Before you post";
/// Agree.
pub const AGREE: &str = "Agree to the rules";

/// Where the person is: the open workspace and channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RulesArgs {
    pub workspace: Option<WorkspaceId>,
    pub channel: Option<ChannelId>,
}

/// What the step shows, while the person still has to agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesStep {
    pub workspace: WorkspaceId,
    /// "Read the rules in #rules, then agree to them to post in Tea Circle."
    pub ask: String,
    /// Open #rules: the channel and its button's words, unless it is open (or there is none).
    pub open_rules: Option<(ChannelId, String)>,
}

/// The step, or nothing (screening off, agreed already, not loaded, no workspace open).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RulesModel {
    pub step: Option<RulesStep>,
    /// The screening for the open workspace has been asked for or is in (no need to ask).
    pub known: bool,
}

impl ViewModel for RulesModel {
    type Args = RulesArgs;

    fn topics(_: &Engine, args: &Self::Args) -> Vec<Topic> {
        let mut topics = vec![Topic::Workspaces];
        if let Some(workspace) = args.workspace {
            topics.extend([Topic::Access(workspace), Topic::Channels(workspace)]);
        }
        topics
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let Some(workspace) = args.workspace else {
            return Self {
                step: None,
                known: true,
            };
        };
        let screening = engine.access().screening(workspace);
        let step = screening.filter(|s| s.enabled && s.awaiting).map(|s| {
            let name = engine
                .workspaces()
                .get(workspace)
                .map_or_else(|| "this workspace".to_owned(), |w| w.name.clone());
            let rules = rules_channel(engine, workspace, s);
            step(workspace, &name, rules, args.channel)
        });
        Self {
            step,
            known: screening.is_some(),
        }
    }
}

/// The rules channel and its name: the one chosen, else the one named "rules".
fn rules_channel(
    engine: &Engine,
    workspace: WorkspaceId,
    screening: &RulesScreening,
) -> Option<(ChannelId, String)> {
    let list = engine.channels().get(workspace)?;
    let found = match screening.rules_channel {
        Some(id) => list.channels.iter().find(|c| c.id == id),
        None => list.channels.iter().find(|c| c.name == RULES_CHANNEL_NAME),
    }?;
    Some((found.id, found.name.clone()))
}

/// The step in `workspace` (named `name`), the rules in `rules`, `open` being the channel open.
#[must_use]
pub fn step(
    workspace: WorkspaceId,
    name: &str,
    rules: Option<(ChannelId, String)>,
    open: Option<ChannelId>,
) -> RulesStep {
    let ask = match &rules {
        Some((id, channel)) if Some(*id) == open => {
            format!("Read the rules above, then agree to them to post in {name}.")
        }
        Some((_, channel)) => {
            format!("Read the rules in #{channel}, then agree to them to post in {name}.")
        }
        None => format!("Agree to {name}'s rules to post here."),
    };
    let open_rules = rules
        .filter(|(id, _)| Some(*id) != open)
        .map(|(id, channel)| (id, format!("Open #{channel}")));
    RulesStep {
        workspace,
        ask,
        open_rules,
    }
}

/// What asks for `workspace`'s screening as the person sees it.
#[must_use]
pub const fn fetch(workspace: WorkspaceId) -> Intent {
    Intent::Access(AccessIntent::FetchRulesScreening { workspace })
}

/// Whether `result` is the server refusing something until the rules are agreed to: a post
/// (`AGREE_FIRST`) or a reaction (`CANNOT_REACT`, which also answers a channel that doesn't let
/// you react). The host asks for the screening again, so the step shows if that is why (a
/// failed message keeps its Try again, which works once agreed).
#[must_use]
pub fn refused_for_rules(result: &Result<Reply, BackendError>) -> bool {
    match result {
        Err(BackendError::Api(error)) => {
            error.message == AGREE_FIRST || error.message == CANNOT_REACT
        }
        _ => false,
    }
}

/// "You can post in Tea Circle now.", said once agreed.
#[must_use]
pub fn agreed(name: &str) -> String {
    format!("You can post in {name} now.")
}

/// Agreeing: the command on its way, and why it failed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Agreeing {
    asking: Option<CommandId>,
    pub error: Option<Failure>,
}

impl Agreeing {
    /// What Agree sends; `None` while one is on its way.
    #[must_use]
    pub fn intent(&self, workspace: WorkspaceId) -> Option<Intent> {
        self.asking
            .is_none()
            .then_some(Intent::Access(AccessIntent::AgreeToRules { workspace }))
    }

    /// It went (or was refused here).
    pub fn sent(&mut self, outcome: &Outcome) {
        self.error = None;
        match sent(outcome) {
            Ok(id) => self.asking = id,
            Err(failure) => self.error = Some(failure),
        }
    }

    #[must_use]
    pub const fn is_agreeing(&self) -> bool {
        self.asking.is_some()
    }

    /// Command `id` answered: true when it agreed.
    pub fn answered(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        if self.asking != Some(id) {
            return false;
        }
        self.asking = None;
        match result {
            Ok(_) => true,
            Err(error) => {
                self.error = Some(Failure::of(error));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ApiError, ErrorCode};

    use super::*;
    use crate::tests::id;

    #[test]
    fn the_step_points_at_the_rules_unless_they_are_open() {
        let (tea, rules, general) = (id("tea"), id("rules"), id("general"));
        let away = step(
            tea,
            "Tea Circle",
            Some((rules, "rules".into())),
            Some(general),
        );
        assert_eq!(
            away.ask,
            "Read the rules in #rules, then agree to them to post in Tea Circle."
        );
        assert_eq!(away.open_rules, Some((rules, "Open #rules".into())));
        let there = step(
            tea,
            "Tea Circle",
            Some((rules, "rules".into())),
            Some(rules),
        );
        assert_eq!(
            there.ask,
            "Read the rules above, then agree to them to post in Tea Circle."
        );
        assert_eq!(there.open_rules, None);
        let none = step(tea, "Tea Circle", None, Some(general));
        assert_eq!(none.ask, "Agree to Tea Circle's rules to post here.");
        assert_eq!(agreed("Tea Circle"), "You can post in Tea Circle now.");
    }

    #[test]
    fn agreeing_waits_once_and_says_why_it_failed() {
        let tea = id("tea");
        let mut agreeing = Agreeing::default();
        assert_eq!(
            agreeing.intent(tea),
            Some(Intent::Access(AccessIntent::AgreeToRules {
                workspace: tea
            }))
        );
        agreeing.sent(&Outcome::Sent(4));
        assert!(agreeing.is_agreeing());
        assert_eq!(agreeing.intent(tea), None, "one at a time");
        assert!(!agreeing.answered(5, &Ok(Reply::Pong)), "not ours");
        let busy = ApiError::new(ErrorCode::Unavailable, "The server is busy.");
        assert!(!agreeing.answered(4, &Err(busy.into())));
        assert!(agreeing.error.as_ref().is_some_and(|e| e.retry));
        agreeing.sent(&Outcome::Sent(6));
        assert!(agreeing.error.is_none());
        assert!(agreeing.answered(6, &Ok(Reply::Pong)));
        assert!(!agreeing.is_agreeing());
    }

    #[test]
    fn the_servers_rules_refusals_ask_for_the_step() {
        let forbidden = |words: &str| -> Result<Reply, BackendError> {
            Err(ApiError::new(ErrorCode::Forbidden, words).into())
        };
        assert!(refused_for_rules(&forbidden(AGREE_FIRST)));
        assert!(refused_for_rules(&forbidden(CANNOT_REACT)));
        assert!(!refused_for_rules(&forbidden("You can't post here.")));
        assert!(!refused_for_rules(&Ok(Reply::Pong)));
    }
}
