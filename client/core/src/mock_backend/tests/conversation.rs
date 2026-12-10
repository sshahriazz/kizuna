//! A channel's settings (slice 5.3), joining, leaving and hiding (5.2),
//! details (5.4), common channels (3.4) and search (12.1), as the server
//! answers them (C21).

use kizuna_contract_conversation::{self as conversation, joining, settings};

use super::*;
use crate::backend::{
    ChannelChange, ChannelDetails, ChannelGone, ChannelPlace, Invite, PersonId, PlacedChannel,
};

fn conv(command: ConversationCommand) -> Command {
    Command::Conversation(command)
}

/// Someone else's workspace like `like` (`n` tells them apart) of
/// `members`, joined by invite: the mock person holds the base role there.
pub(super) fn theirs(b: &mut MockBackend, like: &Workspace, n: u32, members: u32) -> Workspace {
    let w = Workspace {
        id: foreign_id(n),
        slug: format!("theirs-{n}"),
        name: format!("Theirs {n}"),
        owner_id: crate::mock::person_id("mei"),
        default_channel: None,
        member_count: members,
        ..like.clone()
    };
    let code = format!("{n:0>4}PQ7M4D9R");
    b.add_invite_to(
        w.clone(),
        Invite {
            code: code.clone(),
            workspace_id: w.id,
            created_by: w.owner_id,
            created_by_name: "Mei Chen".into(),
            uses: 0,
            max_uses: None,
            expires_at_ms: None,
            created_at_ms: 1,
            revoked: false,
        },
    );
    let Ok(Reply::Directory(DirectoryReply::Joined(joined))) = answer(
        b,
        Command::Directory(DirectoryCommand::AcceptInvite { code }),
    ) else {
        panic!("joined")
    };
    joined
}

fn channel_id(list: &WorkspaceChannels, name: &str) -> ChannelId {
    list.channel_named(name).map(|c| c.id).expect("listed")
}

#[test]
fn the_owner_renames_moves_and_slows_a_channel_and_archives_it() {
    let mut b = MockBackend::connected();
    let club = make(&mut b, "Club", WorkspaceKind::Community);
    let list = fetch(&mut b, club.id);
    let (info, text) = (list.categories[0].id, list.categories[1].id);
    let general = channel_id(&list, "general");
    let mut change = ChannelChange::of(general);
    change.name = Some("lobby".into());
    change.topic = Some("  Say hi  ".into());
    change.slowmode_seconds = Some(30);
    // To the top of Information: #rules and #announcements shift down.
    change.place = Some(ChannelPlace {
        category: Some(info),
        position: 0,
    });
    let Ok(Reply::Conversation(ConversationReply::ChannelUpdated(update))) =
        answer(&mut b, conv(ConversationCommand::UpdateChannel(change)))
    else {
        panic!("updated")
    };
    assert_eq!(
        (
            update.name.as_str(),
            update.topic.as_str(),
            update.slowmode_seconds
        ),
        ("lobby", "Say hi", 30)
    );
    let rules = channel_id(&list, "rules");
    let announcements = channel_id(&list, "announcements");
    assert_eq!(
        update.places,
        [
            PlacedChannel {
                channel: rules,
                category: Some(info),
                position: 1
            },
            PlacedChannel {
                channel: announcements,
                category: Some(info),
                position: 2
            },
            PlacedChannel {
                channel: general,
                category: Some(info),
                position: 0
            },
            // Text channels numbered again: #moderators (C32) moves up.
            PlacedChannel {
                channel: channel_id(&list, "moderators"),
                category: Some(text),
                position: 0
            },
        ]
    );
    assert_eq!(
        names(&fetch(&mut b, club.id)),
        ["lobby", "rules", "announcements", "moderators"]
    );
    // Checked as the server checks.
    let mut taken = ChannelChange::of(rules);
    taken.name = Some("lobby".into());
    assert_eq!(
        answer(&mut b, conv(ConversationCommand::UpdateChannel(taken))),
        refused(ErrorCode::Invalid, &conversation::channel_taken("lobby"))
    );
    let mut slow = ChannelChange::of(rules);
    slow.slowmode_seconds = Some(7);
    assert_eq!(
        answer(&mut b, conv(ConversationCommand::UpdateChannel(slow))),
        refused(ErrorCode::Invalid, settings::BAD_SLOWMODE)
    );
    let mut nowhere = ChannelChange::of(rules);
    nowhere.place = Some(ChannelPlace {
        category: Some(foreign_id(5)),
        position: 0,
    });
    assert_eq!(
        answer(&mut b, conv(ConversationCommand::UpdateChannel(nowhere))),
        refused(ErrorCode::NotFound, conversation::NO_SUCH_CATEGORY)
    );
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::UpdateChannel(ChannelChange::of(
                foreign_id(6)
            )))
        ),
        refused(ErrorCode::NotFound, joining::NO_SUCH_CHANNEL)
    );

    // Archived: off the list; the default channel stays.
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::ArchiveChannel { channel: general })
        ),
        refused(ErrorCode::Invalid, settings::DEFAULT_CANT_ARCHIVE)
    );
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::ArchiveChannel { channel: rules })
        ),
        Ok(Reply::Conversation(ConversationReply::ChannelArchived(
            ChannelGone {
                workspace: club.id,
                channel: rules
            }
        )))
    );
    assert_eq!(
        names(&fetch(&mut b, club.id)),
        ["lobby", "announcements", "moderators"]
    );
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::ArchiveChannel { channel: rules })
        ),
        refused(ErrorCode::NotFound, joining::NO_SUCH_CHANNEL),
        "gone"
    );
    assert!(
        fetch(&mut b, club.id)
            .categories
            .iter()
            .any(|c| c.id == text)
    );
}

#[test]
fn a_member_may_not_change_or_archive_channels() {
    let mut b = MockBackend::connected();
    let mine = make(&mut b, "Club", WorkspaceKind::Community);
    let community = theirs(&mut b, &mine, 3, 4);
    let list = fetch(&mut b, community.id);
    let rules = channel_id(&list, "rules");
    let mut rename = ChannelChange::of(rules);
    rename.topic = Some("x".into());
    let mut slow = ChannelChange::of(rules);
    slow.slowmode_seconds = Some(5);
    let mut moved = ChannelChange::of(rules);
    moved.place = Some(ChannelPlace {
        category: None,
        position: 0,
    });
    for (change, why) in [
        (rename, settings::NO_MANAGE),
        (moved, settings::NO_ARRANGE),
        (slow, settings::NO_SLOWMODE),
    ] {
        assert_eq!(
            answer(&mut b, conv(ConversationCommand::UpdateChannel(change))),
            refused(ErrorCode::Forbidden, why)
        );
    }
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::ArchiveChannel { channel: rules })
        ),
        refused(ErrorCode::Forbidden, settings::NO_MANAGE)
    );
}

#[test]
fn a_team_joins_and_leaves_and_a_community_hides() {
    let mut b = MockBackend::connected();
    let team = make(&mut b, "Acme", WorkspaceKind::Team);
    let list = fetch(&mut b, team.id);
    let (general, random) = (channel_id(&list, "general"), channel_id(&list, "random"));
    let membership = |b: &mut MockBackend, command| match answer(b, conv(command)) {
        Ok(Reply::Conversation(ConversationReply::Membership(c))) => Ok((c.joined, c.hidden)),
        Err(e) => Err(e),
        other => panic!("the channel, got {other:?}"),
    };
    assert_eq!(
        membership(
            &mut b,
            ConversationCommand::LeaveChannel { channel: random }
        ),
        Ok((false, false))
    );
    assert_eq!(names(&fetch(&mut b, team.id)), ["general"], "joined only");
    let Ok(Reply::Conversation(ConversationReply::Browsed { channels, .. })) = answer(
        &mut b,
        conv(ConversationCommand::BrowseChannels {
            workspace: team.id,
            query: String::new(),
        }),
    ) else {
        panic!("browsed")
    };
    let browsed: Vec<(&str, bool)> = channels
        .iter()
        .map(|c| (c.name.as_str(), c.joined))
        .collect();
    assert_eq!(browsed, [("general", true), ("random", false)], "by name");
    assert_eq!(
        membership(&mut b, ConversationCommand::JoinChannel { channel: random }),
        Ok((true, false))
    );
    assert_eq!(names(&fetch(&mut b, team.id)), ["general", "random"]);
    for (command, why) in [
        (
            ConversationCommand::LeaveChannel { channel: general },
            joining::DEFAULT_STAYS,
        ),
        (
            ConversationCommand::HideChannel {
                channel: random,
                hidden: true,
            },
            joining::LEAVE_INSTEAD,
        ),
    ] {
        assert_eq!(
            membership(&mut b, command),
            refused(ErrorCode::Invalid, why).map(|_| (false, false))
        );
    }

    let club = make(&mut b, "Club", WorkspaceKind::Community);
    let list = fetch(&mut b, club.id);
    let rules = channel_id(&list, "rules");
    assert_eq!(
        membership(&mut b, ConversationCommand::JoinChannel { channel: rules }),
        refused(ErrorCode::Invalid, joining::EVERY_CHANNEL_LISTED).map(|_| (false, false))
    );
    assert_eq!(
        membership(
            &mut b,
            ConversationCommand::HideChannel {
                channel: rules,
                hidden: true
            }
        ),
        // A community's list says no channel is joined (C32).
        Ok((false, true))
    );
    let list = fetch(&mut b, club.id);
    assert_eq!(
        names(&list),
        ["rules", "announcements", "general", "moderators"],
        "still listed"
    );
    assert!(list.channel(rules).is_some_and(|c| c.hidden));
    let club_general = channel_id(&list, "general");
    assert_eq!(
        membership(
            &mut b,
            ConversationCommand::HideChannel {
                channel: club_general,
                hidden: true
            }
        ),
        refused(ErrorCode::Invalid, joining::DEFAULT_STAYS).map(|_| (false, false))
    );
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::BrowseChannels {
                workspace: club.id,
                query: "a".repeat(joining::BROWSE_QUERY_MAX + 1),
            })
        ),
        refused(ErrorCode::Invalid, joining::BROWSE_QUERY_TOO_LONG)
    );
}

#[test]
fn details_common_channels_and_search_answer_as_the_server() {
    let mut b = MockBackend::connected();
    let team = make(&mut b, "Acme", WorkspaceKind::Team);
    let list = fetch(&mut b, team.id);
    let (general, random) = (channel_id(&list, "general"), channel_id(&list, "random"));
    let details = |b: &mut MockBackend, channel| match answer(
        b,
        conv(ConversationCommand::FetchChannelDetails { channel }),
    ) {
        Ok(Reply::Conversation(ConversationReply::Details(d))) => *d,
        other => panic!("details, got {other:?}"),
    };
    let ChannelDetails {
        everyone,
        members,
        can_manage,
        created_by_name,
        ..
    } = details(&mut b, general);
    assert!(everyone && members.is_empty() && can_manage);
    assert_eq!(created_by_name, crate::mock::name_of(crate::mock::ME));
    let d = details(&mut b, random);
    assert!(!d.everyone);
    assert_eq!(d.members, [crate::mock::ME_ID]);

    let common = |b: &mut MockBackend, person: PersonId| match answer(
        b,
        conv(ConversationCommand::FetchCommonChannels {
            workspace: team.id,
            person,
        }),
    ) {
        Ok(Reply::Conversation(ConversationReply::CommonChannels(ids))) => ids,
        other => panic!("common, got {other:?}"),
    };
    assert_eq!(common(&mut b, crate::mock::ME_ID), [general, random]);
    assert!(common(&mut b, foreign_id(4)).is_empty(), "not a member");

    let search = |b: &mut MockBackend, query: &str| {
        answer(
            b,
            conv(ConversationCommand::SearchChannels {
                query: query.into(),
                workspace: None,
                limit: 0,
            }),
        )
    };
    let Ok(Reply::Conversation(ConversationReply::ChannelMatches(found))) = answer(
        &mut b,
        conv(ConversationCommand::SearchChannels {
            query: " #RAN".into(),
            workspace: Some(team.id),
            limit: 0,
        }),
    ) else {
        panic!("found")
    };
    assert_eq!(found.iter().map(|c| c.id).collect::<Vec<_>>(), [random]);
    assert_eq!(
        search(&mut b, ""),
        Ok(Reply::Conversation(ConversationReply::ChannelMatches(
            Vec::new()
        ))),
        "nothing for nothing"
    );
    assert_eq!(
        search(&mut b, &"a".repeat(65)),
        refused(
            ErrorCode::Invalid,
            kizuna_contract_conversation::search::SEARCH_TOO_LONG
        )
    );
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::SearchChannels {
                query: "gen".into(),
                workspace: Some(foreign_id(7)),
                limit: 0,
            })
        ),
        refused(ErrorCode::Forbidden, conversation::NOT_A_MEMBER)
    );
}
