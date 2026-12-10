//! Conversation's commands about being in a channel: browsing a
//! workspace's channels, joining and leaving a team's, hiding a
//! community's.

use kizuna_client_core::backend::{
    Channel, ChannelId, ChannelKind, ConversationCommand, ConversationReply, ErrorCode,
    WorkspaceId, WorkspaceKind,
};
use kizuna_contract_conversation::{self as conversation, joining};

use super::{channel_named, channels, create, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "browse_channels",
        covers: &[joining::BROWSE_CHANNELS],
        run: browse_channels,
    },
    Scenario {
        name: "join_channel",
        covers: &[joining::JOIN_CHANNEL],
        run: join_channel,
    },
    Scenario {
        name: "leave_channel",
        covers: &[joining::LEAVE_CHANNEL],
        run: leave_channel,
    },
    Scenario {
        name: "hide_channel",
        covers: &[joining::HIDE_CHANNEL],
        run: hide_channel,
    },
];

/// The names of the channels `workspace` lists for the person.
fn listed(w: &mut dyn World, workspace: WorkspaceId) -> Result<Vec<String>, Failure> {
    Ok(channels(w, workspace)?
        .channels
        .iter()
        .map(|c| c.name.clone())
        .collect())
}

/// The person's answer to joining, leaving or hiding: the channel as they
/// see it now.
fn membership(w: &mut dyn World, command: ConversationCommand) -> Result<Channel, Failure> {
    Ok(want!(
        w.me().conversation(command)?,
        ConversationReply::Membership(c) => c
    ))
}

fn leave(channel: ChannelId) -> ConversationCommand {
    ConversationCommand::LeaveChannel { channel }
}

fn join(channel: ChannelId) -> ConversationCommand {
    ConversationCommand::JoinChannel { channel }
}

fn browse_channels(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    w.me().conversation(ConversationCommand::CreateChannel {
        workspace: team.id,
        name: "plans".into(),
        kind: ChannelKind::Text,
        category: None,
        private: false,
        topic: String::new(),
        members: Vec::new(),
    })?;
    let random = channel_named(&channels(w, team.id)?, "random")?;
    membership(w, leave(random))?;
    let browse = |query: &str| ConversationCommand::BrowseChannels {
        workspace: team.id,
        query: query.into(),
    };
    let found = |reply| match reply {
        ConversationReply::Browsed {
            workspace,
            channels,
        } => Ok((
            workspace,
            channels
                .iter()
                .map(|c| (c.name.clone(), c.joined))
                .collect::<Vec<_>>(),
        )),
        other => Err(Failure::new(format!("expected browsed, got {other:?}"))),
    };
    same!(
        found(w.me().conversation(browse(""))?)?,
        (
            team.id,
            vec![
                ("general".to_owned(), true),
                ("plans".to_owned(), true),
                ("random".to_owned(), false)
            ]
        ),
        "every channel, by name, joined or not"
    );
    same!(
        found(w.me().conversation(browse(" PL "))?)?,
        (team.id, vec![("plans".to_owned(), true)]),
        "by part of the name"
    );
    w.me().refused(
        browse(&"p".repeat(joining::BROWSE_QUERY_MAX + 1)),
        ErrorCode::Invalid,
        joining::BROWSE_QUERY_TOO_LONG,
    )?;
    let theirs = w.their_workspace(WorkspaceKind::Team)?;
    w.me().refused(
        ConversationCommand::BrowseChannels {
            workspace: theirs.workspace,
            query: String::new(),
        },
        ErrorCode::Forbidden,
        conversation::NOT_A_MEMBER,
    )
}

fn join_channel(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let random = channel_named(&channels(w, team.id)?, "random")?;
    membership(w, leave(random))?;
    let joined = membership(w, join(random))?;
    same!(
        (joined.id, joined.joined, joined.hidden),
        (random, true, false),
        "#random joined"
    );
    same!(listed(w, team.id)?, ["general", "random"], "listed again");
    w.me().refused(
        join(unknown()),
        ErrorCode::NotFound,
        joining::NO_SUCH_CHANNEL,
    )?;
    let club = create(w, "Club", WorkspaceKind::Community)?;
    let rules = channel_named(&channels(w, club.id)?, "rules")?;
    w.me().refused(
        join(rules),
        ErrorCode::Invalid,
        joining::EVERY_CHANNEL_LISTED,
    )
}

fn leave_channel(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let list = channels(w, team.id)?;
    let (general, random) = (
        channel_named(&list, "general")?,
        channel_named(&list, "random")?,
    );
    let left = membership(w, leave(random))?;
    same!((left.id, left.joined), (random, false), "#random left");
    same!(listed(w, team.id)?, ["general"], "off the sidebar");
    w.me()
        .refused(leave(general), ErrorCode::Invalid, joining::DEFAULT_STAYS)?;
    w.me().refused(
        leave(unknown()),
        ErrorCode::NotFound,
        joining::NO_SUCH_CHANNEL,
    )?;
    let club = create(w, "Club", WorkspaceKind::Community)?;
    let rules = channel_named(&channels(w, club.id)?, "rules")?;
    w.me().refused(
        leave(rules),
        ErrorCode::Invalid,
        joining::EVERY_CHANNEL_LISTED,
    )
}

fn hide_channel(w: &mut dyn World) -> Result<(), Failure> {
    let club = create(w, "Club", WorkspaceKind::Community)?;
    let list = channels(w, club.id)?;
    let (general, rules) = (
        channel_named(&list, "general")?,
        channel_named(&list, "rules")?,
    );
    let hide = |channel, hidden| ConversationCommand::HideChannel { channel, hidden };
    let hidden = membership(w, hide(rules, true))?;
    same!(
        (hidden.id, hidden.joined, hidden.hidden),
        (rules, false, true),
        "#rules hidden (a community's list says none is joined)"
    );
    let still = channels(w, club.id)?;
    same!(
        still.channel_named("rules").map(|c| c.hidden),
        Some(true),
        "still listed, flagged"
    );
    let shown = membership(w, hide(rules, false))?;
    same!(shown.hidden, false, "#rules shown again");
    w.me().refused(
        hide(general, true),
        ErrorCode::Invalid,
        joining::DEFAULT_STAYS,
    )?;
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let random = channel_named(&channels(w, team.id)?, "random")?;
    w.me().refused(
        hide(random, true),
        ErrorCode::Invalid,
        joining::LEAVE_INSTEAD,
    )
}
