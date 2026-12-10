//! DMs and groups (slices 9.1, 9.2), threads (9.3, 9.4) and forums (9.5),
//! as the server answers them (C21).

use kizuna_contract_conversation::{self as conversation, forums, group_dms, threads};

use super::conversation::theirs;
use super::*;
use crate::backend::{
    Dm, DmQuery, ForumPostChange, ForumQuery, ForumSort, ForumTag, PersonId, TagDraft,
    ThreadFollowing, ThreadsQuery,
};
use crate::mock::{ME_ID, person_id};

fn conv(command: ConversationCommand) -> Command {
    Command::Conversation(command)
}

fn dm(result: Result<Reply, BackendError>) -> Dm {
    match result {
        Ok(Reply::Conversation(ConversationReply::Dm(dm))) => dm,
        other => panic!("a DM, got {other:?}"),
    }
}

fn open(b: &mut MockBackend, people: &[PersonId]) -> Result<Reply, BackendError> {
    answer(
        b,
        conv(ConversationCommand::OpenDm {
            people: people.to_vec(),
        }),
    )
}

fn dms(b: &mut MockBackend, query: DmQuery) -> (Vec<ChannelId>, bool) {
    match answer(b, conv(ConversationCommand::FetchDms(query))) {
        Ok(Reply::Conversation(ConversationReply::Dms(page))) => {
            (page.dms.iter().map(|d| d.channel).collect(), page.more)
        }
        other => panic!("DMs, got {other:?}"),
    }
}

#[test]
fn dms_open_once_and_groups_grow_rename_and_are_left() {
    let mut b = MockBackend::connected();
    let mine = make(&mut b, "Acme", WorkspaceKind::Team);
    // Ada (the mock person), then Mei, Priya and eleven more.
    theirs(&mut b, &mine, 2, 14);
    let (mei, priya) = (person_id("mei"), person_id("priya"));
    assert_eq!(
        open(&mut b, &[ME_ID]),
        refused(ErrorCode::Invalid, conversation::ONE_PERSON)
    );
    assert_eq!(
        open(&mut b, &[foreign_id(9)]),
        refused(ErrorCode::Forbidden, conversation::CANT_DM),
        "shares no workspace"
    );
    let with_mei = dm(open(&mut b, &[mei]));
    assert!(!with_mei.group && with_mei.participants == [mei]);
    assert_eq!(dm(open(&mut b, &[mei, ME_ID])), with_mei, "the same one");
    let group = dm(open(&mut b, &[mei, priya]));
    assert!(group.group && group.channel != with_mei.channel);

    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::RenameGroupDm {
                channel: with_mei.channel,
                name: "Us".into(),
            })
        ),
        refused(ErrorCode::Invalid, group_dms::NOT_A_GROUP)
    );
    let named = dm(answer(
        &mut b,
        conv(ConversationCommand::RenameGroupDm {
            channel: group.channel,
            name: "  Plans  ".into(),
        }),
    ));
    assert_eq!(named.name, "Plans");
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::AddToGroupDm {
                channel: group.channel,
                people: vec![ME_ID],
            })
        ),
        refused(ErrorCode::Invalid, group_dms::NOBODY_TO_ADD)
    );
    let crowd: Vec<PersonId> = crate::mock::PEOPLE
        .iter()
        .map(|p| person_id(p.id))
        .collect();
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::AddToGroupDm {
                channel: group.channel,
                people: crowd.clone(),
            })
        ),
        refused(ErrorCode::Invalid, group_dms::TOO_MANY_PEOPLE)
    );
    let third = crowd.get(3).copied().expect("a fourth person");
    let grown = dm(answer(
        &mut b,
        conv(ConversationCommand::AddToGroupDm {
            channel: group.channel,
            people: vec![mei, third],
        }),
    ));
    assert_eq!(grown.participants, [mei, priya, third], "Mei once");

    // Newest first, a page at a time, found by name.
    let both = dms(&mut b, DmQuery::default());
    assert_eq!(both.0.len(), 2);
    let first = dms(
        &mut b,
        DmQuery {
            limit: 1,
            ..DmQuery::default()
        },
    );
    assert!(first.1, "more");
    let last = b_last(&mut b, &first.0);
    assert_eq!([first.0, last].concat(), both.0);
    assert_eq!(
        dms(
            &mut b,
            DmQuery {
                query: "plan".into(),
                ..DmQuery::default()
            }
        )
        .0,
        [group.channel]
    );
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::FetchDms(DmQuery {
                query: "x".repeat(conversation::DM_QUERY_MAX + 1),
                ..DmQuery::default()
            }))
        ),
        refused(ErrorCode::Invalid, conversation::DM_QUERY_TOO_LONG)
    );

    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::LeaveGroupDm {
                channel: group.channel
            })
        ),
        Ok(Reply::Conversation(ConversationReply::LeftDm {
            channel: group.channel
        }))
    );
    assert_eq!(dms(&mut b, DmQuery::default()).0, [with_mei.channel]);
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::LeaveGroupDm {
                channel: group.channel
            })
        ),
        Ok(Reply::Conversation(ConversationReply::LeftDm {
            channel: group.channel
        })),
        "not in it any more: the same answer (C32)"
    );
}

/// The page after `page` (one DM each).
fn b_last(b: &mut MockBackend, page: &[ChannelId]) -> Vec<ChannelId> {
    let Ok(Reply::Conversation(ConversationReply::Dms(all))) =
        answer(b, conv(ConversationCommand::FetchDms(DmQuery::default())))
    else {
        panic!("DMs")
    };
    let last = page
        .last()
        .and_then(|c| all.dms.iter().find(|d| d.channel == *c));
    let last = last.expect("on the first page");
    dms(
        b,
        DmQuery {
            limit: 1,
            after: Some((last.channel, last.activity_ms)),
            ..DmQuery::default()
        },
    )
    .0
}

#[test]
fn a_thread_is_made_once_followed_and_listed() {
    let mut b = MockBackend::connected();
    let team = make(&mut b, "Acme", WorkspaceKind::Team);
    let general = fetch(&mut b, team.id)
        .channel_named("general")
        .map(|c| c.id)
        .expect("general");
    let (_, events) = exchange(&mut b, say(general, "Lunch?"));
    let Some(Event::Reply(_, Ok(Reply::Messaging(MessagingReply::MessageSent { id: root, .. })))) =
        events.first()
    else {
        panic!("sent: {events:?}")
    };
    let root = *root;
    let create = |b: &mut MockBackend, message| {
        answer(
            b,
            conv(ConversationCommand::CreateThread {
                channel: general,
                message,
            }),
        )
    };
    let Ok(Reply::Conversation(ConversationReply::Thread(thread))) = create(&mut b, root) else {
        panic!("a thread")
    };
    assert_eq!(
        (thread.channel, thread.root, thread.following),
        (general, Some(root), true)
    );
    assert_eq!(
        create(&mut b, root),
        Ok(Reply::Conversation(ConversationReply::Thread(
            thread.clone()
        ))),
        "the same one"
    );
    assert_eq!(
        create(&mut b, foreign_id(3)),
        refused(ErrorCode::NotFound, threads::NO_SUCH_ROOT)
    );

    let followed = |b: &mut MockBackend| match answer(
        b,
        conv(ConversationCommand::FetchFollowedThreads(
            ThreadsQuery::default(),
        )),
    ) {
        Ok(Reply::Conversation(ConversationReply::FollowedThreads(page))) => page
            .threads
            .iter()
            .map(|t| (t.thread.id, t.root.as_ref().map(|m| m.text.clone())))
            .collect::<Vec<_>>(),
        other => panic!("threads, got {other:?}"),
    };
    assert_eq!(followed(&mut b), [(thread.id, Some("Lunch?".to_owned()))]);
    let unfollow = conv(ConversationCommand::SetThreadFollowing {
        thread: thread.id,
        following: false,
    });
    assert_eq!(
        answer(&mut b, unfollow),
        Ok(Reply::Conversation(ConversationReply::ThreadFollowing(
            ThreadFollowing {
                thread: thread.id,
                following: false
            }
        )))
    );
    assert!(followed(&mut b).is_empty());
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::SetThreadFollowing {
                thread: foreign_id(4),
                following: true,
            })
        ),
        refused(ErrorCode::NotFound, threads::NO_SUCH_THREAD)
    );
}

#[test]
fn a_forum_s_tags_and_posts_change_as_the_server_s() {
    let mut b = MockBackend::connected();
    let team = make(&mut b, "Acme", WorkspaceKind::Team);
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(forum))) = answer(
        &mut b,
        with(team.id, "ideas", ChannelKind::Forum, false, ""),
    ) else {
        panic!("a forum")
    };
    let forum = forum.id;
    let older = b.add_forum_post(forum, "Dark mode").expect("a post");
    let newer = b.add_forum_post(forum, "Offline").expect("a post");
    let draft = |name: &str| TagDraft {
        id: None,
        name: name.into(),
        emoji: String::new(),
    };
    let tags = |result| match result {
        Ok(Reply::Conversation(ConversationReply::ForumTags(t))) => t.tags,
        other => panic!("tags, got {other:?}"),
    };
    let set = |forum, drafts| {
        conv(ConversationCommand::SetForumTags {
            forum,
            tags: drafts,
        })
    };
    let made: Vec<ForumTag> = tags(answer(
        &mut b,
        set(forum, vec![draft("Bug"), draft("Idea")]),
    ));
    let names: Vec<(&str, i32)> = made.iter().map(|t| (t.name.as_str(), t.position)).collect();
    assert_eq!(names, [("Bug", 0), ("Idea", 1)]);
    let (bug, idea) = (made[0].id, made[1].id);
    assert_eq!(
        answer(&mut b, set(forum, vec![draft("bug"), draft("Bug")])),
        refused(ErrorCode::Invalid, forums::TAG_TAKEN)
    );

    let mut change = ForumPostChange::of(older);
    change.tags = Some(vec![idea, bug]);
    change.pinned = Some(true);
    change.title = Some("  Dark theme ".into());
    let Ok(Reply::Conversation(ConversationReply::ForumPostUpdated(updated))) =
        answer(&mut b, conv(ConversationCommand::UpdateForumPost(change)))
    else {
        panic!("updated")
    };
    assert_eq!(
        (updated.title.as_str(), updated.tags.as_slice()),
        ("Dark theme", [bug, idea].as_slice()),
        "the forum's order"
    );
    assert!(updated.pinned_at_ms.is_some());

    let page = |b: &mut MockBackend, query: ForumQuery| match answer(
        b,
        conv(ConversationCommand::FetchForumPosts(query)),
    ) {
        Ok(Reply::Conversation(ConversationReply::ForumPosts(page))) => page,
        other => panic!("posts, got {other:?}"),
    };
    let all = page(&mut b, ForumQuery::first(forum));
    let order: Vec<ChannelId> = all.posts.iter().map(|p| p.thread.id).collect();
    assert_eq!(order, [older, newer], "pinned first");
    assert_eq!(all.tags, made);
    assert!(all.next.is_none());
    let one = page(
        &mut b,
        ForumQuery {
            limit: 1,
            ..ForumQuery::first(forum)
        },
    );
    let rest = page(
        &mut b,
        ForumQuery {
            after: one.next,
            ..ForumQuery::first(forum)
        },
    );
    assert_eq!(
        (
            one.posts.len(),
            rest.posts.iter().map(|p| p.thread.id).collect::<Vec<_>>()
        ),
        (1, vec![newer])
    );
    let tagged = page(
        &mut b,
        ForumQuery {
            sort: ForumSort::Newest,
            tags: vec![idea],
            ..ForumQuery::first(forum)
        },
    );
    assert_eq!(tagged.posts.len(), 1);

    // Idea goes: off the post too.
    let kept = tags(answer(
        &mut b,
        set(
            forum,
            vec![TagDraft {
                id: Some(bug),
                ..draft("Bugs")
            }],
        ),
    ));
    assert_eq!(
        (kept.len(), kept[0].id, kept[0].name.as_str()),
        (1, bug, "Bugs")
    );
    let all = page(&mut b, ForumQuery::first(forum));
    assert_eq!(all.posts[0].tags, [bug]);
    assert!(
        matches!(
            page_err(&mut b, forum, idea),
            Ok(Reply::Conversation(ConversationReply::ForumPosts(p))) if p.posts.is_empty()
        ),
        "a tag gone matches nothing (C32)"
    );
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::UpdateForumPost(ForumPostChange::of(
                foreign_id(8)
            )))
        ),
        refused(ErrorCode::NotFound, forums::NO_SUCH_POST)
    );
    assert_eq!(
        answer(
            &mut b,
            conv(ConversationCommand::FetchForumPosts(ForumQuery::first(
                team.default_channel
                    .as_ref()
                    .map(|c| c.id)
                    .expect("general")
            )))
        ),
        refused(ErrorCode::NotFound, forums::NO_SUCH_FORUM),
        "not a forum"
    );
}

/// Posts in `forum` with `tag`, which it doesn't have.
fn page_err(
    b: &mut MockBackend,
    forum: ChannelId,
    tag: crate::backend::ForumTagId,
) -> Result<Reply, BackendError> {
    answer(
        b,
        conv(ConversationCommand::FetchForumPosts(ForumQuery {
            tags: vec![tag],
            ..ForumQuery::first(forum)
        })),
    )
}
