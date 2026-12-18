//! Rules screening (slice 10.6): whether people who join are asked to agree to the rules
//! before they post, and where the rules are (a channel everyone sees; none chosen: the one
//! named "rules"). Turning it off lets in those still waiting.
//!
//! - **Topics:** [`Topic::Access`] (the screening, whether the person may change it),
//!   [`Topic::Channels`] (the channels the rules may be in), [`Topic::Workspaces`] (the owner).

use kizuna_client_core::backend::{ChannelId, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::Fetch;

use super::overview::ChannelChoice;
use super::words as w;
use super::{Loading, May, owns};
use crate::ViewModel;

/// The capability changing it needs.
pub const MANAGE_WORKSPACE: &str = "manage_workspace";

/// Which workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreeningArgs {
    pub workspace: WorkspaceId,
}

/// The rules screening page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreeningModel {
    pub workspace: WorkspaceId,
    pub state: Loading,
    pub error: Option<String>,
    pub enabled: bool,
    /// The choices for the rules channel: first "The channel named #rules" (`None`), then
    /// every channel everyone sees.
    pub channels: Vec<(Option<ChannelId>, String)>,
    pub chosen: usize,
    pub may: May,
}

impl ViewModel for ScreeningModel {
    type Args = ScreeningArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Workspaces,
            Topic::Channels(args.workspace),
            Topic::Access(args.workspace),
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let ws = args.workspace;
        let access = engine.access();
        let screening = access.screening(ws);
        let error = access.error(Fetch::Screening(ws)).map(str::to_owned);
        let state = match (screening, &error) {
            (Some(_), _) => Loading::Ready,
            (None, Some(_)) => Loading::Failed,
            (None, None) => Loading::Loading,
        };
        let public: Vec<ChannelChoice> = engine.channels().get(ws).map_or_else(Vec::new, |l| {
            l.channels
                .iter()
                .filter(|c| !c.is_private)
                .map(|c| ChannelChoice {
                    id: c.id,
                    label: format!("#{}", c.name),
                })
                .collect()
        });
        let mut channels = vec![(None, w::RULES_NAMED.to_owned())];
        channels.extend(public.into_iter().map(|c| (Some(c.id), c.label)));
        let chosen = screening
            .and_then(|s| s.rules_channel)
            .and_then(|id| channels.iter().position(|(c, _)| *c == Some(id)))
            .unwrap_or(0);
        Self {
            workspace: ws,
            state,
            error,
            enabled: screening.is_some_and(|s| s.enabled),
            channels,
            chosen,
            may: if owns(engine, ws) {
                May::yes()
            } else {
                May::of(engine, ws, MANAGE_WORKSPACE)
            },
        }
    }
}
