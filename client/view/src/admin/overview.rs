//! Overview (slice 4.6; the sample's `admin.overview`; docs/04 §9.8 *Stat tile and chart*): the
//! workspace's numbers as stat tiles (members, channels, messages this week), members by role
//! as a bar chart whose numbers are a table too, the activity chart over time (coming soon:
//! the server counts no days yet), then its details: name, description, icon (its picture, or
//! its initials on its colour), default channel; a community's Discover listing (public or
//! private, category, language: its owner's); and its owner, who may hand it on.
//!
//! - **Topics:** [`Topic::Workspaces`] (the name, description, icon, default channel, owner,
//!   listing), [`Topic::People`] (the owner's name), [`Topic::Access`] (the roles and their
//!   member counts, who may manage the workspace, and whether the person may change it),
//!   [`Topic::Channels`] (the default channel's choices), [`Topic::Uploads`] (a new icon
//!   picture on its way).
//! - **Args:** the numbers are an answer no store keeps (`messaging.fetch_workspace_stats`):
//!   the page asks and hands it in ([`OverviewArgs::stats`]).
//! - **Draft:** what the person changed and hasn't saved is the page's
//!   ([`super::overview_draft::OverviewDraft`]): the change it makes, and what is wrong with it.

use std::sync::Arc;

use kizuna_client_core::backend::directory::limits as rules;
use kizuna_client_core::backend::media::PictureFor;
use kizuna_client_core::backend::{
    AttachmentId, ChannelId, PersonId, RoleId, Subject, WorkspaceCategory, WorkspaceId,
    WorkspaceKind, WorkspaceStats, WorkspaceVisibility,
};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::{Fetch, UploadId, UploadState};

use super::words as w;
use super::{Answer, Loading, May, name_of, owns};
use crate::ViewModel;

/// The capability changing the workspace needs.
pub const MANAGE_WORKSPACE: &str = "manage_workspace";
/// The roles a new workspace starts with (the base role and two more): the chart's skeleton
/// stands for as many bars, so the default set lands where it stood.
pub const CHART_ROWS_LOADING: usize = 3;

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
    /// "1,284"; "—" while it isn't known (the tile shows a skeleton while loading).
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

/// A new icon picture on its way, or why it didn't go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureUpload {
    /// Nothing on its way.
    Idle,
    /// Uploading: what share is in (0 to 100).
    Going { upload: UploadId, percent: u8 },
    /// Given up on: the words, and Try again.
    Failed { upload: UploadId, why: String },
    /// Uploaded, but the server wouldn't put it on the workspace: its words, and Try again.
    NotUsed { why: String },
}

/// A community's Discover listing: its owner's to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub public: bool,
    pub category: WorkspaceCategory,
    /// A BCP 47 tag; empty: not given.
    pub language: String,
    /// "Not given", then the fixed categories.
    pub categories: Arc<[(WorkspaceCategory, &'static str)]>,
    /// "Not given", then the languages offered (and this one, if it isn't).
    pub languages: Arc<[(String, String)]>,
    /// Only the owner may make it public or private (the contract's words when not).
    pub may: May,
    /// Only the owner may set its category and language.
    pub may_list: May,
}

/// Who ownership may go to: members holding one of these roles, or these people (granted
/// Manage workspace), the owner left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Managers {
    pub roles: Vec<RoleId>,
    pub people: Vec<PersonId>,
    pub owner: Option<PersonId>,
}

impl Managers {
    /// Whether `person`, holding `roles`, may manage the workspace (and isn't its owner).
    #[must_use]
    pub fn includes(&self, person: PersonId, roles: &[RoleId]) -> bool {
        self.owner != Some(person)
            && (self.people.contains(&person) || roles.iter().any(|r| self.roles.contains(r)))
    }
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
    /// Its icon colour (`0..ICON_COLOURS`); `None`: the default.
    pub icon_colour: Option<u32>,
    /// It has an uploaded picture for its icon.
    pub has_picture: bool,
    /// That picture.
    pub icon: Option<AttachmentId>,
    pub picture: PictureUpload,
    /// A community's listing; `None` for a team.
    pub listing: Option<Listing>,
    /// Whether the person may change the name, description, icon and default channel.
    pub may_edit: May,
    /// Whether the person may hand the workspace on (its owner only).
    pub may_transfer: May,
    pub managers: Managers,
}

impl ViewModel for OverviewModel {
    type Args = OverviewArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::People,
            Topic::Workspaces,
            Topic::Channels(args.workspace),
            Topic::Access(args.workspace),
            Topic::Uploads,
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
        let access = engine.access();
        let roles = access.roles(ws);
        let chart = if roles.is_some() {
            Loading::Ready
        } else if access.error(Fetch::Roles(ws)).is_some() {
            Loading::Failed
        } else {
            Loading::Loading
        };
        let channels = channel_choices(engine, ws);
        let default_channel = workspace
            .and_then(|w| w.default_channel.as_ref())
            .and_then(|d| channels.iter().position(|c| c.id == d.id));
        let you_own = owns(engine, ws);
        let may_edit = if you_own {
            May::yes()
        } else {
            May::of(engine, ws, MANAGE_WORKSPACE)
        };
        let about = workspace.map(|w| w.about.clone()).unwrap_or_default();
        let community = workspace.is_some_and(|w| w.kind == WorkspaceKind::Community);
        let listing = community.then(|| Listing {
            public: workspace.is_some_and(|w| w.visibility == WorkspaceVisibility::Public),
            category: about.category,
            categories: std::iter::once((WorkspaceCategory::Unspecified, w::NOT_GIVEN))
                .chain(WorkspaceCategory::ALL.iter().map(|c| (*c, c.label())))
                .collect(),
            languages: language_choices(&about.language).into(),
            language: about.language.clone(),
            may: if you_own {
                May::yes()
            } else {
                May::no(rules::VISIBILITY_OWNER_ONLY)
            },
            may_list: if you_own {
                May::yes()
            } else {
                May::no(rules::LISTING_OWNER_ONLY)
            },
        });
        Self {
            workspace: ws,
            known: workspace.is_some(),
            name: workspace.map(|w| w.name.clone()).unwrap_or_default(),
            description: about.description.clone(),
            kind_line: workspace
                .map(|w| kind_line(w.kind, w.visibility.label()))
                .unwrap_or_default(),
            owner: workspace
                .map(|w| name_of(engine, w.owner_id))
                .unwrap_or_default(),
            you_own,
            tiles: tiles(&args.stats),
            stats,
            members_by_role: roles.map_or_else(Vec::new, |r| {
                r.roles
                    .iter()
                    .map(|role| Bar {
                        label: role.name.clone(),
                        value: role.member_count,
                        value_text: w::number(role.member_count.into()),
                    })
                    .collect()
            }),
            chart,
            channels,
            default_channel,
            icon_colour: about.icon_colour,
            has_picture: about.icon.is_some(),
            icon: about.icon,
            picture: picture(engine, ws),
            listing,
            may_edit,
            may_transfer: if you_own {
                May::yes()
            } else {
                May::no(rules::OWNER_ONLY)
            },
            managers: managers(engine, ws),
        }
    }
}

/// The numbers' tiles: "—" until they come.
fn tiles(stats: &Answer<WorkspaceStats>) -> Vec<Tile> {
    let got = match stats {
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
    vec![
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
    ]
}

/// The channels every member can see, in the list's order.
fn channel_choices(engine: &Engine, ws: WorkspaceId) -> Vec<ChannelChoice> {
    engine.channels().get(ws).map_or_else(Vec::new, |l| {
        l.channels
            .iter()
            .filter(|c| !c.is_private)
            .map(|c| ChannelChoice {
                id: c.id,
                label: format!("#{}", c.name),
            })
            .collect()
    })
}

/// "Not given", the languages Discover offers, and `current` if it isn't one of them.
fn language_choices(current: &str) -> Vec<(String, String)> {
    let mut out = vec![(String::new(), w::NOT_GIVEN.to_owned())];
    out.extend(
        w::LANGUAGES
            .iter()
            .map(|(tag, name)| ((*tag).to_owned(), (*name).to_owned())),
    );
    if !current.is_empty() && !out.iter().any(|(tag, _)| tag == current) {
        out.push((current.to_owned(), current.to_owned()));
    }
    out
}

/// The icon picture on its way, if one is.
fn picture(engine: &Engine, ws: WorkspaceId) -> PictureUpload {
    let of = PictureFor::Icon(ws);
    match engine.uploads().picture(of) {
        None => engine
            .uploads()
            .unused(of)
            .map_or(PictureUpload::Idle, |u| PictureUpload::NotUsed {
                why: u.why.clone(),
            }),
        Some(u) => match &u.state {
            UploadState::Failed(why) => PictureUpload::Failed {
                upload: u.id,
                why: why.clone(),
            },
            state => PictureUpload::Going {
                upload: u.id,
                percent: percent(state, u.size_bytes),
            },
        },
    }
}

/// How much of an upload `size` bytes long is in.
fn percent(state: &UploadState, size: u64) -> u8 {
    let sent = match state {
        UploadState::Sending { sent, .. } => *sent,
        UploadState::Ready(_) => size,
        _ => 0,
    };
    let share = sent.saturating_mul(100) / size.max(1);
    u8::try_from(share.min(100)).unwrap_or(100)
}

/// Who may manage the workspace, by its roles' grants (the server decides: its refusal shows).
fn managers(engine: &Engine, ws: WorkspaceId) -> Managers {
    let owner = engine.workspaces().get(ws).map(|w| w.owner_id);
    let Some(roles) = engine.access().roles(ws) else {
        return Managers {
            owner,
            ..Managers::default()
        };
    };
    let mut out = Managers {
        owner,
        ..Managers::default()
    };
    for grant in roles
        .grants
        .iter()
        .filter(|g| g.capability == MANAGE_WORKSPACE)
    {
        match grant.to {
            Subject::Role(role) => out.roles.push(role),
            Subject::Person(person) => out.people.push(person),
        }
    }
    out
}

/// "Community · Public".
fn kind_line(kind: WorkspaceKind, visibility: &str) -> String {
    let kind = match kind {
        WorkspaceKind::Team => w::TEAM,
        WorkspaceKind::Community => w::COMMUNITY,
    };
    format!("{kind} · {visibility}")
}
