//! Conversation's commands about direct messages: opening one (with one
//! person or several), the list of them, and a group's people, name and
//! leaving it.

use kizuna_client_core::backend::{
    ChannelId, ConversationCommand, ConversationReply, Dm, DmPage, DmQuery, ErrorCode, PersonId,
    WorkspaceKind,
};
use kizuna_contract_conversation::{self as conversation, group_dms};

use super::{create, invite_link, numbered, sorted, unknown};
use crate::Failure;
use crate::world::{Person, World};
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "open_dm",
        covers: &[conversation::OPEN_DM],
        run: open_dm,
    },
    Scenario {
        name: "fetch_dms",
        covers: &[conversation::FETCH_DMS],
        run: fetch_dms,
    },
    Scenario {
        name: "add_to_group_dm",
        covers: &[group_dms::ADD_TO_GROUP_DM],
        run: add_to_group_dm,
    },
    Scenario {
        name: "rename_group_dm",
        covers: &[group_dms::RENAME_GROUP_DM],
        run: rename_group_dm,
    },
    Scenario {
        name: "leave_group_dm",
        covers: &[group_dms::LEAVE_GROUP_DM],
        run: leave_group_dm,
    },
];

/// `N` people who joined a new team of the person's.
fn people<const N: usize>(w: &mut dyn World) -> Result<[Person; N], Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let link = invite_link(w, team.id)?;
    let joined = (0..N)
        .map(|_| w.joins(team.id, &link.code))
        .collect::<Result<Vec<_>, _>>()?;
    joined
        .try_into()
        .map_err(|_| Failure::new(format!("{N} people didn't join")))
}

fn open(people: &[PersonId]) -> ConversationCommand {
    ConversationCommand::OpenDm {
        people: people.to_vec(),
    }
}

/// The DM the person has with `people` (opened now, or the one they had).
fn dm(w: &mut dyn World, people: &[PersonId]) -> Result<Dm, Failure> {
    Ok(want!(
        w.me().conversation(open(people))?,
        ConversationReply::Dm(dm) => dm
    ))
}

fn page(w: &mut dyn World, query: DmQuery) -> Result<DmPage, Failure> {
    Ok(want!(
        w.me().conversation(ConversationCommand::FetchDms(query))?,
        ConversationReply::Dms(page) => page
    ))
}

fn ids(page: &DmPage) -> Vec<ChannelId> {
    page.dms.iter().map(|d| d.channel).collect()
}

fn open_dm(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let [first, second] = people(w)?;
    let (a, b) = (first.id, second.id);
    let with_a = dm(w, &[a])?;
    same!(
        (with_a.group, with_a.participants.clone(), with_a.created_by),
        (false, vec![a], Some(me)),
        "a DM with {}",
        first.find
    );
    same!(
        dm(w, &[a, me])?.channel,
        with_a.channel,
        "the same one again"
    );
    let group = dm(w, &[a, b])?;
    same!(
        (group.group, sorted(group.participants.clone())),
        (true, sorted(vec![a, b])),
        "a group"
    );
    ensure!(group.channel != with_a.channel, "a group of its own");
    w.me()
        .refused(open(&[me]), ErrorCode::Invalid, conversation::ONE_PERSON)?;
    let stranger = w.stranger()?;
    w.me().refused(
        open(&[stranger.id]),
        ErrorCode::Forbidden,
        conversation::CANT_DM,
    )
}

fn fetch_dms(w: &mut dyn World) -> Result<(), Failure> {
    let [first, second] = people(w)?;
    let (a, b) = (first.id, second.id);
    let with_a = dm(w, &[a])?.channel;
    let group = dm(w, &[a, b])?.channel;
    let all = page(w, DmQuery::default())?;
    same!(
        (sorted(ids(&all)), all.more),
        (sorted(vec![with_a, group]), false),
        "both, on one page"
    );
    let first = page(
        w,
        DmQuery {
            limit: 1,
            ..DmQuery::default()
        },
    )?;
    ensure!(first.more, "one page of one: more to come: {first:?}");
    let last = first
        .dms
        .last()
        .ok_or_else(|| Failure::new("a page of one, empty"))?;
    let rest = page(
        w,
        DmQuery {
            after: Some((last.channel, last.activity_ms)),
            ..DmQuery::default()
        },
    )?;
    same!(
        [ids(&first), ids(&rest)].concat(),
        ids(&all),
        "the pages, in the list's order"
    );
    w.me().conversation(ConversationCommand::RenameGroupDm {
        channel: group,
        name: "Plans".into(),
    })?;
    let found = page(
        w,
        DmQuery {
            query: " plan ".into(),
            ..DmQuery::default()
        },
    )?;
    same!(ids(&found), [group], "found by its name");
    w.me().refused(
        ConversationCommand::FetchDms(DmQuery {
            query: "x".repeat(conversation::DM_QUERY_MAX + 1),
            ..DmQuery::default()
        }),
        ErrorCode::Invalid,
        conversation::DM_QUERY_TOO_LONG,
    )
}

fn add_to_group_dm(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let [first, second, third] = people(w)?;
    let (a, b, c) = (first.id, second.id, third.id);
    let with_a = dm(w, &[a])?.channel;
    let group = dm(w, &[a, b])?.channel;
    let add =
        |channel, people: Vec<PersonId>| ConversationCommand::AddToGroupDm { channel, people };
    let grown = want!(
        w.me().conversation(add(group, vec![a, c]))?,
        ConversationReply::Dm(dm) => dm
    );
    same!(
        (grown.channel, sorted(grown.participants.clone())),
        (group, sorted(vec![a, b, c])),
        "{} in too, {} once",
        third.find,
        first.find
    );
    w.me().refused(
        add(group, vec![me]),
        ErrorCode::Invalid,
        group_dms::NOBODY_TO_ADD,
    )?;
    let crowd: Vec<PersonId> = (1..=group_dms::GROUP_DM_PEOPLE_MAX).map(numbered).collect();
    w.me().refused(
        add(group, crowd),
        ErrorCode::Invalid,
        group_dms::TOO_MANY_PEOPLE,
    )?;
    w.me().refused(
        add(with_a, vec![b]),
        ErrorCode::Invalid,
        group_dms::NOT_A_GROUP,
    )?;
    w.me().refused(
        add(unknown(), vec![b]),
        ErrorCode::NotFound,
        group_dms::NO_SUCH_DM,
    )
}

fn rename_group_dm(w: &mut dyn World) -> Result<(), Failure> {
    let [first, second] = people(w)?;
    let (a, b) = (first.id, second.id);
    let with_a = dm(w, &[a])?.channel;
    let group = dm(w, &[a, b])?.channel;
    let rename = |channel, name: &str| ConversationCommand::RenameGroupDm {
        channel,
        name: name.into(),
    };
    let named = want!(
        w.me().conversation(rename(group, "  Plans  "))?,
        ConversationReply::Dm(dm) => dm
    );
    same!(
        (named.channel, named.name.as_str()),
        (group, "Plans"),
        "named"
    );
    w.me().refused(
        rename(group, &"n".repeat(group_dms::GROUP_NAME_MAX + 1)),
        ErrorCode::Invalid,
        group_dms::GROUP_NAME_TOO_LONG,
    )?;
    w.me().refused(
        rename(with_a, "Us"),
        ErrorCode::Invalid,
        group_dms::NOT_A_GROUP,
    )
}

fn leave_group_dm(w: &mut dyn World) -> Result<(), Failure> {
    let [first, second] = people(w)?;
    let (a, b) = (first.id, second.id);
    let with_a = dm(w, &[a])?.channel;
    let group = dm(w, &[a, b])?.channel;
    let leave = |channel| ConversationCommand::LeaveGroupDm { channel };
    same!(
        w.me().conversation(leave(group))?,
        ConversationReply::LeftDm { channel: group },
        "left"
    );
    same!(
        ids(&page(w, DmQuery::default())?),
        [with_a],
        "off the person's list"
    );
    same!(
        w.me().conversation(leave(group))?,
        ConversationReply::LeftDm { channel: group },
        "not in it any more: the same answer"
    );
    w.me()
        .refused(leave(with_a), ErrorCode::Invalid, group_dms::NOT_A_GROUP)
}
