//! Conversation's commands about one channel: its settings (renaming,
//! its topic, slow mode, moving it), archiving it, its details, the
//! channels two people share and the switcher's search.

use kizuna_client_core::backend::{
    ChannelChange, ChannelGone, ChannelId, ChannelKind, ChannelPlace, ConversationCommand,
    ConversationReply, ErrorCode, PlacedChannel, WorkspaceKind,
};
use kizuna_contract_conversation::{self as conversation, details, joining, search, settings};

use super::{channel_named, channels, create, joined_theirs, sorted, unknown, with_member};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "update_channel",
        covers: &[settings::UPDATE_CHANNEL],
        run: update_channel,
    },
    Scenario {
        name: "archive_channel",
        covers: &[settings::ARCHIVE_CHANNEL],
        run: archive_channel,
    },
    Scenario {
        name: "fetch_channel_details",
        covers: &[details::FETCH_CHANNEL_DETAILS],
        run: fetch_channel_details,
    },
    Scenario {
        name: "fetch_common_channels",
        covers: &[conversation::FETCH_COMMON_CHANNELS],
        run: fetch_common_channels,
    },
    Scenario {
        name: "search_channels",
        covers: &[search::SEARCH_CHANNELS],
        run: search_channels,
    },
];

fn update(change: ChannelChange) -> ConversationCommand {
    ConversationCommand::UpdateChannel(change)
}

/// A private channel of the person's in `workspace`, named `name`.
fn private(
    w: &mut dyn World,
    workspace: kizuna_client_core::backend::WorkspaceId,
    name: &str,
) -> Result<ChannelId, Failure> {
    let made = w.me().conversation(ConversationCommand::CreateChannel {
        workspace,
        name: name.into(),
        kind: ChannelKind::Text,
        category: None,
        private: true,
        topic: String::new(),
        members: Vec::new(),
    })?;
    Ok(want!(made, ConversationReply::ChannelCreated(c) => c.id))
}

fn update_channel(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let list = channels(w, team.id)?;
    let (general, random) = (
        channel_named(&list, "general")?,
        channel_named(&list, "random")?,
    );
    let mut change = ChannelChange::of(random);
    change.name = Some("chat".into());
    change.topic = Some("  Anything goes  ".into());
    change.slowmode_seconds = Some(30);
    let updated = want!(
        w.me().conversation(update(change))?,
        ConversationReply::ChannelUpdated(u) => u
    );
    same!(
        (
            updated.workspace,
            updated.channel,
            updated.name.as_str(),
            updated.topic.as_str(),
            updated.slowmode_seconds,
            updated.places.len()
        ),
        (team.id, random, "chat", "Anything goes", 30, 0),
        "#random renamed, with a topic and slow mode, not moved"
    );
    let mut first = ChannelChange::of(random);
    first.place = Some(ChannelPlace {
        category: None,
        position: 0,
    });
    let moved = want!(
        w.me().conversation(update(first))?,
        ConversationReply::ChannelUpdated(u) => u
    );
    let placed = |channel, position| PlacedChannel {
        channel,
        category: None,
        position,
    };
    same!(
        sorted_places(moved.places),
        sorted_places(vec![placed(random, 0), placed(general, 1)]),
        "#chat first, #general after it"
    );
    let mut taken = ChannelChange::of(random);
    taken.name = Some("general".into());
    w.me().refused(
        update(taken),
        ErrorCode::Invalid,
        &conversation::channel_taken("general"),
    )?;
    let mut odd = ChannelChange::of(random);
    odd.slowmode_seconds = Some(7);
    w.me()
        .refused(update(odd), ErrorCode::Invalid, settings::BAD_SLOWMODE)?;
    let mut nowhere = ChannelChange::of(random);
    nowhere.place = Some(ChannelPlace {
        category: Some(unknown()),
        position: 0,
    });
    w.me().refused(
        update(nowhere),
        ErrorCode::NotFound,
        conversation::NO_SUCH_CATEGORY,
    )?;
    let mut gone = ChannelChange::of(unknown());
    gone.topic = Some("Hello".into());
    w.me()
        .refused(update(gone), ErrorCode::NotFound, joining::NO_SUCH_CHANNEL)?;

    // A member of someone else's team manages none of its channels.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let their_general = channel_named(&channels(w, theirs.id)?, "general")?;
    let mut rename = ChannelChange::of(their_general);
    rename.topic = Some("Mine now".into());
    w.me()
        .refused(update(rename), ErrorCode::Forbidden, settings::NO_MANAGE)?;
    let mut arrange = ChannelChange::of(their_general);
    arrange.place = Some(ChannelPlace {
        category: None,
        position: 1,
    });
    w.me()
        .refused(update(arrange), ErrorCode::Forbidden, settings::NO_ARRANGE)?;
    let mut slow = ChannelChange::of(their_general);
    slow.slowmode_seconds = Some(5);
    w.me()
        .refused(update(slow), ErrorCode::Forbidden, settings::NO_SLOWMODE)
}

fn sorted_places(mut places: Vec<PlacedChannel>) -> Vec<PlacedChannel> {
    places.sort_by_key(|p| (p.channel, p.position));
    places
}

fn archive_channel(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let list = channels(w, team.id)?;
    let (general, random) = (
        channel_named(&list, "general")?,
        channel_named(&list, "random")?,
    );
    let archive = |channel| ConversationCommand::ArchiveChannel { channel };
    same!(
        w.me().conversation(archive(random))?,
        ConversationReply::ChannelArchived(ChannelGone {
            workspace: team.id,
            channel: random,
        }),
        "#random archived"
    );
    let left: Vec<ChannelId> = channels(w, team.id)?
        .channels
        .iter()
        .map(|c| c.id)
        .collect();
    same!(left, [general], "#random off the list");
    w.me().refused(
        archive(random),
        ErrorCode::NotFound,
        joining::NO_SUCH_CHANNEL,
    )?;
    w.me().refused(
        archive(general),
        ErrorCode::Invalid,
        settings::DEFAULT_CANT_ARCHIVE,
    )?;
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let their_general = channel_named(&channels(w, theirs.id)?, "general")?;
    w.me().refused(
        archive(their_general),
        ErrorCode::Forbidden,
        settings::NO_MANAGE,
    )
}

fn fetch_channel_details(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, joiner) = with_member(w, WorkspaceKind::Team)?;
    let list = channels(w, team.id)?;
    let (general, random) = (
        channel_named(&list, "general")?,
        channel_named(&list, "random")?,
    );
    let secret = private(w, team.id, "secret")?;
    let fetch = |channel| ConversationCommand::FetchChannelDetails { channel };
    let of_general = want!(
        w.me().conversation(fetch(general))?,
        ConversationReply::Details(d) => d
    );
    same!(
        (
            of_general.channel.id,
            of_general.channel.created_by,
            of_general.everyone,
            of_general.members.len(),
            of_general.can_manage
        ),
        (general, Some(me), true, 0, true),
        "#general: everyone's, the person's to manage"
    );
    ensure!(
        !of_general.created_by_name.is_empty(),
        "#general's maker named: {of_general:?}"
    );
    let of_random = want!(
        w.me().conversation(fetch(random))?,
        ConversationReply::Details(d) => d
    );
    same!(
        (of_random.everyone, sorted(of_random.members.clone())),
        (false, sorted(vec![me, joiner.id])),
        "a team's #random: its joined members"
    );
    let of_secret = want!(
        w.me().conversation(fetch(secret))?,
        ConversationReply::Details(d) => d
    );
    same!(
        (
            of_secret.everyone,
            of_secret.members.clone(),
            of_secret.channel.is_private,
            of_secret.channel.member_count
        ),
        (false, vec![me], true, 1),
        "a private channel: its maker alone"
    );
    w.me().refused(
        fetch(unknown()),
        ErrorCode::NotFound,
        joining::NO_SUCH_CHANNEL,
    )
}

fn fetch_common_channels(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, joiner) = with_member(w, WorkspaceKind::Team)?;
    let list = channels(w, team.id)?;
    let (general, random) = (
        channel_named(&list, "general")?,
        channel_named(&list, "random")?,
    );
    let secret = private(w, team.id, "secret")?;
    let common = |person| ConversationCommand::FetchCommonChannels {
        workspace: team.id,
        person,
    };
    same!(
        w.me().conversation(common(joiner.id))?,
        ConversationReply::CommonChannels(vec![general, random]),
        "with {}: the public ones, in order",
        joiner.find
    );
    same!(
        w.me().conversation(common(me))?,
        ConversationReply::CommonChannels(vec![general, random, secret]),
        "with themself: every one they see"
    );
    let stranger = w.stranger()?;
    same!(
        w.me().conversation(common(stranger.id))?,
        ConversationReply::CommonChannels(Vec::new()),
        "with someone not in it: none"
    );
    let theirs = w.their_workspace(WorkspaceKind::Team)?;
    w.me().refused(
        ConversationCommand::FetchCommonChannels {
            workspace: theirs.workspace,
            person: theirs.owner,
        },
        ErrorCode::Forbidden,
        conversation::NOT_A_MEMBER,
    )
}

fn search_channels(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let random = channel_named(&channels(w, team.id)?, "random")?;
    let find = |query: &str, workspace| ConversationCommand::SearchChannels {
        query: query.into(),
        workspace,
        limit: 0,
    };
    let ids = |reply| match reply {
        ConversationReply::ChannelMatches(found) => {
            Ok(found.iter().map(|c| c.id).collect::<Vec<_>>())
        }
        other => Err(Failure::new(format!("expected matches, got {other:?}"))),
    };
    same!(
        ids(w.me().conversation(find(" #RAN", Some(team.id)))?)?,
        [random],
        "#ran in the team"
    );
    same!(
        ids(w.me().conversation(find("random", None))?)?,
        [random],
        "random anywhere"
    );
    same!(
        ids(w.me().conversation(find(" ", None))?)?,
        Vec::<ChannelId>::new(),
        "nothing asked: nothing found"
    );
    w.me().refused(
        find(&"r".repeat(search::SEARCH_QUERY_MAX + 1), None),
        ErrorCode::Invalid,
        search::SEARCH_TOO_LONG,
    )?;
    let theirs = w.their_workspace(WorkspaceKind::Team)?;
    w.me().refused(
        find("general", Some(theirs.workspace)),
        ErrorCode::Forbidden,
        conversation::NOT_A_MEMBER,
    )
}
