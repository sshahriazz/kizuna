//! Overview (slice 4.6; the sample's `admin.overview`; docs/04 §9.8 *Stat tile and chart*): the
//! workspace's numbers as stat tiles (members, channels, messages this week), members by role
//! as a bar chart whose numbers are a table too, the activity chart over time (coming soon:
//! the server counts no days yet), and the workspace's name, description, default channel
//! and owner, which its admins change here.
//!
//! - **Topics:** [`Topic::Workspaces`] (the name, description, default channel, owner),
//!   [`Topic::People`] (the owner's name), [`Topic::Access`] (the roles and their member
//!   counts, and whether the person may change the workspace), [`Topic::Channels`] (the
//!   default channel's choices).
//! - **Args:** the numbers are an answer no store keeps (`messaging.fetch_workspace_stats`):
//!   the page asks and hands it in ([`OverviewArgs::stats`]).

use kizuna_client_core::backend::{ChannelId, WorkspaceId, WorkspaceKind, WorkspaceStats};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::Fetch;

use super::words as w;
use super::{Answer, Loading, May, name_of, owns};
use crate::ViewModel;

/// The capability changing the workspace needs.
pub const MANAGE_WORKSPACE: &str = "manage_workspace";

/// Which workspace, and its numbers as the server last said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewArgs {
    pub workspace: WorkspaceId,
    pub stats: Answer<WorkspaceStats>,
}

/// A stat tile: its label, its value, and both as one name ("Members: 1,284").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    pub label: &'static str,
    /// "1,284"; "—" until the numbers come.
    pub value: String,
    pub a11y_label: String,
}

/// One bar of a chart: what it counts, how many, and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bar {
    pub label: String,
    pub value: u32,
    /// "1,246".
    pub value_text: String,
}

/// A channel the default channel may be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelChoice {
    pub id: ChannelId,
    /// "#general".
    pub label: String,
}

/// The overview page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewModel {
    pub workspace: WorkspaceId,
    /// `false` once the workspace is gone from the list (left, or deleted).
    pub known: bool,
    pub name: String,
    pub description: String,
    /// "Community · Public", "Team · Private".
    pub kind_line: String,
    pub owner: String,
    /// You are the owner.
    pub you_own: bool,
    pub tiles: Vec<Tile>,
    pub stats: Loading,
    /// The roles' member counts, most senior first, the base role last.
    pub members_by_role: Vec<Bar>,
    pub chart: Loading,
    /// The channels new members may land in, in the list's order, and the chosen one.
    pub channels: Vec<ChannelChoice>,
    pub default_channel: Option<usize>,
    /// Whether the person may change the name, description and default channel.
    pub may_edit: May,
}

impl ViewModel for OverviewModel {
    type Args = OverviewArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::People,
            Topic::Workspaces,
            Topic::Channels(args.workspace),
            Topic::Access(args.workspace),
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let ws = args.workspace;
        let workspace = engine.workspaces().get(ws);
        let stats = match &args.stats {
            Answer::Waiting => Loading::Loading,
            Answer::Failed => Loading::Failed,
            Answer::Got(_) => Loading::Ready,
        };
        let got = match &args.stats {
            Answer::Got(s) => Some(s),
            _ => None,
        };
        let tile = |label: &'static str, value: Option<String>| {
            let value = value.unwrap_or_else(|| w::NO_NUMBER.to_owned());
            Tile {
                label,
                a11y_label: format!("{label}: {value}"),
                value,
            }
        };
        let tiles = vec![
            tile(
                w::TILE_MEMBERS,
                got.map(|s| w::number(s.member_count.into())),
            ),
            tile(
                w::TILE_CHANNELS,
                got.map(|s| w::number(s.channel_count.into())),
            ),
            tile(
                w::TILE_MESSAGES,
                got.map(|s| w::number(s.messages_this_week)),
            ),
        ];
        let access = engine.access();
        let roles = access.roles(ws);
        let members_by_role = roles.map_or_else(Vec::new, |r| {
            r.roles
                .iter()
                .map(|role| Bar {
                    label: role.name.clone(),
                    value: role.member_count,
                    value_text: w::number(role.member_count.into()),
                })
                .collect()
        });
        let chart = if roles.is_some() {
            Loading::Ready
        } else if access.error(Fetch::Roles(ws)).is_some() {
            Loading::Failed
        } else {
            Loading::Loading
        };
        let channels: Vec<ChannelChoice> = engine.channels().get(ws).map_or_else(Vec::new, |l| {
            l.channels
                .iter()
                .filter(|c| !c.is_private)
                .map(|c| ChannelChoice {
                    id: c.id,
                    label: format!("#{}", c.name),
                })
                .collect()
        });
        let default_channel = workspace
            .and_then(|w| w.default_channel.as_ref())
            .and_then(|d| channels.iter().position(|c| c.id == d.id));
        let you_own = owns(engine, ws);
        let may_edit = if you_own {
            May::yes()
        } else {
            May::of(engine, ws, MANAGE_WORKSPACE)
        };
        Self {
            workspace: ws,
            known: workspace.is_some(),
            name: workspace.map(|w| w.name.clone()).unwrap_or_default(),
            description: workspace
                .map(|w| w.about.description.clone())
                .unwrap_or_default(),
            kind_line: workspace
                .map(|w| kind_line(w.kind, w.visibility.label()))
                .unwrap_or_default(),
            owner: workspace
                .map(|w| name_of(engine, w.owner_id))
                .unwrap_or_default(),
            you_own,
            tiles,
            stats,
            members_by_role,
            chart,
            channels,
            default_channel,
            may_edit,
        }
    }
}

/// "Community · Public".
fn kind_line(kind: WorkspaceKind, visibility: &str) -> String {
    let kind = match kind {
        WorkspaceKind::Team => w::TEAM,
        WorkspaceKind::Community => w::COMMUNITY,
    };
    format!("{kind} · {visibility}")
}
