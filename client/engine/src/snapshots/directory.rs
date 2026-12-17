//! The rail and the sidebar as kept (O5): the person's workspaces in rail
//! order, and each workspace's channels and categories as the server last
//! listed them.

use kizuna_client_core::backend::{
    Category, Channel, ChannelKind, ChannelList, ChannelRef, Workspace, WorkspaceAbout,
    WorkspaceCategory, WorkspaceChannels, WorkspaceId, WorkspaceKind, WorkspaceVisibility,
};
use serde::{Deserialize, Serialize};

use super::record::{id, parse};

#[derive(Serialize, Deserialize)]
pub(super) struct WorkspaceValue {
    id: String,
    slug: String,
    name: String,
    community: bool,
    owner: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default_channel: Option<(String, String)>,
    members: u32,
    created_ms: i64,
    joined_ms: i64,
    public: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon_colour: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct ChannelsValue {
    categories: Vec<(String, String, i32)>,
    channels: Vec<ChannelValue>,
    /// A community's list: every channel seen (else a team's, joined).
    all: bool,
    may_create_channels: bool,
    may_create_categories: bool,
}

#[derive(Serialize, Deserialize)]
struct ChannelValue {
    id: String,
    kind: KindValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    topic: String,
    position: i32,
    members: u32,
    private: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_by: Option<String>,
    created_ms: i64,
    can_post: bool,
    can_mention_everyone: bool,
    joined: bool,
    hidden: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    slowmode_s: u32,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum KindValue {
    Text,
    Announcement,
    Forum,
}

/// serde's `skip_serializing_if` takes a reference.
fn is_zero(n: &u32) -> bool {
    *n == 0
}

pub(super) fn encode_workspace(w: &Workspace) -> WorkspaceValue {
    WorkspaceValue {
        id: id(w.id),
        slug: w.slug.clone(),
        name: w.name.clone(),
        community: w.kind == WorkspaceKind::Community,
        owner: id(w.owner_id),
        default_channel: w
            .default_channel
            .as_ref()
            .map(|c| (id(c.id), c.name.clone())),
        members: w.member_count,
        created_ms: w.created_at_ms,
        joined_ms: w.joined_at_ms,
        public: w.visibility == WorkspaceVisibility::Public,
        description: w.about.description.clone(),
        icon_colour: w.about.icon_colour,
        category: w.about.category.as_db().map(str::to_owned),
        language: w.about.language.clone(),
        icon: w.about.icon.map(id),
    }
}

/// # Errors
/// An id isn't one.
pub(super) fn decode_workspace(w: WorkspaceValue) -> Result<Workspace, String> {
    Ok(Workspace {
        id: parse(&w.id, "a workspace")?,
        slug: w.slug,
        name: w.name,
        kind: if w.community {
            WorkspaceKind::Community
        } else {
            WorkspaceKind::Team
        },
        owner_id: parse(&w.owner, "a workspace's owner")?,
        default_channel: w
            .default_channel
            .map(|(channel, name)| {
                Ok::<_, String>(ChannelRef {
                    id: parse(&channel, "a default channel")?,
                    name,
                })
            })
            .transpose()?,
        member_count: w.members,
        created_at_ms: w.created_ms,
        joined_at_ms: w.joined_ms,
        visibility: if w.public {
            WorkspaceVisibility::Public
        } else {
            WorkspaceVisibility::Private
        },
        about: WorkspaceAbout {
            description: w.description,
            icon_colour: w.icon_colour,
            category: WorkspaceCategory::from_db(w.category.as_deref()),
            language: w.language,
            icon: w.icon.map(|i| parse(&i, "an icon")).transpose()?,
        },
    })
}

pub(super) fn encode_channels(list: &WorkspaceChannels) -> ChannelsValue {
    ChannelsValue {
        categories: list
            .categories
            .iter()
            .map(|c| (id(c.id), c.name.clone(), c.position))
            .collect(),
        channels: list.channels.iter().map(channel).collect(),
        all: list.channel_list == ChannelList::All,
        may_create_channels: list.may_create_channels,
        may_create_categories: list.may_create_categories,
    }
}

fn channel(c: &Channel) -> ChannelValue {
    ChannelValue {
        id: id(c.id),
        kind: match c.kind {
            ChannelKind::Text => KindValue::Text,
            ChannelKind::Announcement => KindValue::Announcement,
            ChannelKind::Forum => KindValue::Forum,
        },
        category: c.category_id.map(id),
        name: c.name.clone(),
        topic: c.topic.clone(),
        position: c.position,
        members: c.member_count,
        private: c.is_private,
        created_by: c.created_by.map(id),
        created_ms: c.created_at_ms,
        can_post: c.can_post,
        can_mention_everyone: c.can_mention_everyone,
        joined: c.joined,
        hidden: c.hidden,
        slowmode_s: c.slowmode_seconds,
    }
}

/// `workspace`'s list kept in `value`.
///
/// # Errors
/// An id isn't one.
pub(super) fn decode_channels(
    workspace: WorkspaceId,
    value: ChannelsValue,
) -> Result<WorkspaceChannels, String> {
    let categories = value
        .categories
        .into_iter()
        .map(|(category, name, position)| {
            Ok(Category {
                id: parse(&category, "a category")?,
                workspace_id: workspace,
                name,
                position,
            })
        })
        .collect::<Result<_, String>>()?;
    let channels = value
        .channels
        .into_iter()
        .map(|c| {
            Ok(Channel {
                id: parse(&c.id, "a channel")?,
                workspace_id: workspace,
                kind: match c.kind {
                    KindValue::Text => ChannelKind::Text,
                    KindValue::Announcement => ChannelKind::Announcement,
                    KindValue::Forum => ChannelKind::Forum,
                },
                category_id: c.category.map(|i| parse(&i, "a category")).transpose()?,
                name: c.name,
                topic: c.topic,
                position: c.position,
                member_count: c.members,
                is_private: c.private,
                created_by: c.created_by.map(|p| parse(&p, "a maker")).transpose()?,
                created_at_ms: c.created_ms,
                can_post: c.can_post,
                can_mention_everyone: c.can_mention_everyone,
                joined: c.joined,
                hidden: c.hidden,
                slowmode_seconds: c.slowmode_s,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(WorkspaceChannels {
        workspace_id: workspace,
        categories,
        channels,
        channel_list: if value.all {
            ChannelList::All
        } else {
            ChannelList::Joined
        },
        may_create_channels: value.may_create_channels,
        may_create_categories: value.may_create_categories,
    })
}
