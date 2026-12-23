//! Conversation's commands: a workspace's channels and categories.

use kizuna_client_core::backend::{
    CategoryId, ChannelKind, ChannelList, ConversationCommand, ConversationReply, ErrorCode, Push,
    WorkspaceChannels, WorkspaceId, WorkspaceKind,
};
use kizuna_contract_conversation as conversation;

use super::{channels, create, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "fetch_channels",
        covers: &[conversation::FETCH_CHANNELS],
        run: fetch_channels,
    },
    Scenario {
        name: "create_channel",
        covers: &[conversation::CREATE_CHANNEL],
        run: create_channel,
    },
    Scenario {
        name: "create_category",
        covers: &[conversation::CREATE_CATEGORY],
        run: create_category,
    },
];

/// The channels' names, in sidebar order.
fn names(list: &WorkspaceChannels) -> Vec<&str> {
    list.channels.iter().map(|c| c.name.as_str()).collect()
}

/// The sidebar's groups: each category's name ("" for none) with its
/// channels' names.
fn sections(list: &WorkspaceChannels) -> Vec<(&str, Vec<&str>)> {
    list.sections()
        .into_iter()
        .map(|(category, inside)| {
            (
                category.map_or("", |c| c.name.as_str()),
                inside.into_iter().map(|c| c.name.as_str()).collect(),
            )
        })
        .collect()
}

fn fetch_channels(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let list = channels(w, team.id)?;
    same!(names(&list), ["general", "random"], "a team's channels");
    ensure!(list.categories.is_empty(), "a team's categories: {list:?}");
    same!(
        (
            list.channel_list,
            list.may_create_channels,
            list.may_create_categories
        ),
        (ChannelList::Joined, true, true),
        "a team, its owner's"
    );
    let club = create(w, "Club", WorkspaceKind::Community)?;
    let list = channels(w, club.id)?;
    same!(
        sections(&list),
        [
            ("Information", vec!["rules", "announcements"]),
            ("Text channels", vec!["general", "moderators"]),
        ],
        "a community's channels, its owner's view"
    );
    let private: Vec<&str> = list
        .channels
        .iter()
        .filter(|c| c.is_private)
        .map(|c| c.name.as_str())
        .collect();
    same!(private, ["moderators"], "its private channels");
    same!(
        (
            list.channel_list,
            list.may_create_channels,
            list.may_create_categories
        ),
        (ChannelList::All, true, true),
        "a community, its owner's"
    );
    let theirs = w.their_workspace(WorkspaceKind::Team)?;
    w.me().refused(
        ConversationCommand::FetchChannels {
            workspace: theirs.workspace,
        },
        ErrorCode::Forbidden,
        conversation::NOT_A_MEMBER,
    )
}

/// A channel in `workspace` (no category).
fn channel(
    workspace: WorkspaceId,
    name: &str,
    kind: ChannelKind,
    private: bool,
    topic: &str,
) -> ConversationCommand {
    ConversationCommand::CreateChannel {
        workspace,
        name: name.into(),
        kind,
        category: None,
        private,
        topic: topic.into(),
        members: Vec::new(),
    }
}

fn create_channel(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let plans = want!(
        w.me().conversation(channel(team.id, " plans ", ChannelKind::Text, false, "  Next year  "))?,
        ConversationReply::ChannelCreated(c) => c
    );
    same!(
        (
            plans.workspace_id,
            plans.name.as_str(),
            plans.category_id,
            plans.position,
            plans.topic.as_str(),
            plans.created_by,
            plans.is_private,
            plans.kind
        ),
        (
            team.id,
            "plans",
            None::<CategoryId>,
            2,
            "Next year",
            Some(me),
            false,
            ChannelKind::Text
        ),
        "#plans, last"
    );
    // The workspace's other members hear it; the maker has its answer.
    w.me()
        .expect_quiet("channel_created", |p| matches!(p, Push::ChannelCreated(_)))?;
    w.me().refused(
        channel(team.id, "plans", ChannelKind::Text, false, ""),
        ErrorCode::Invalid,
        &conversation::channel_taken("plans"),
    )?;
    let secret = want!(
        w.me().conversation(channel(team.id, "secret", ChannelKind::Text, true, ""))?,
        ConversationReply::ChannelCreated(c) => c
    );
    same!(
        (secret.is_private, secret.member_count),
        (true, 1),
        "private: its maker's alone"
    );
    let news = want!(
        w.me().conversation(channel(team.id, "news", ChannelKind::Announcement, false, ""))?,
        ConversationReply::ChannelCreated(c) => c
    );
    same!(
        (news.kind, news.can_post),
        (ChannelKind::Announcement, true),
        "an announcement channel: its maker posts"
    );
    let ideas = want!(
        w.me().conversation(channel(team.id, "ideas", ChannelKind::Forum, false, ""))?,
        ConversationReply::ChannelCreated(c) => c
    );
    same!(ideas.kind, ChannelKind::Forum, "a forum");
    w.me().refused(
        ConversationCommand::CreateChannel {
            workspace: team.id,
            name: "later".into(),
            kind: ChannelKind::Text,
            category: Some(unknown()),
            private: false,
            topic: String::new(),
            members: Vec::new(),
        },
        ErrorCode::NotFound,
        conversation::NO_SUCH_CATEGORY,
    )
}

fn create_category(w: &mut dyn World) -> Result<(), Failure> {
    let club = create(w, "Club", WorkspaceKind::Community)?;
    let category = |name: &str| ConversationCommand::CreateCategory {
        workspace: club.id,
        name: name.into(),
    };
    let made = want!(
        w.me().conversation(category("  Plans "))?,
        ConversationReply::CategoryCreated(c) => c
    );
    same!(
        (made.workspace_id, made.name.as_str(), made.position),
        (club.id, "Plans", 2),
        "Plans, after the template's two"
    );
    w.me().expect_quiet("category_created", |p| {
        matches!(p, Push::CategoryCreated(_))
    })?;
    w.me().refused(
        category("plans"),
        ErrorCode::Invalid,
        &conversation::category_taken("plans"),
    )
}
