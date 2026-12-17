//! DMs and groups, threads and forums (C21), scripted: what each intent
//! sends, the topics each answer and push marks, and what a signed-in
//! connection fetches again.

use kizuna_client_core::backend::{
    Dm, DmPage, DmQuery, FollowedThread, FollowedThreads, ForumPage, ForumPost, ForumQuery,
    ForumTag, ForumTags, Thread, ThreadFollowing, ThreadsQuery,
};

use super::*;
use crate::support::commands::{profiles, subscribe_presence};

fn dm(channel: &str, with: &[&str], activity_ms: i64) -> Dm {
    Dm {
        channel: ch(channel),
        participants: with.iter().map(|p| id(p)).collect(),
        created_by: None,
        created_at_ms: 1,
        last_seq: 0,
        last_message: None,
        activity_ms,
        group: with.len() > 1,
        name: String::new(),
    }
}

fn dms(e: &Engine) -> Vec<ChannelId> {
    e.dms().list().iter().map(|d| d.channel).collect()
}

/// `command` among what was sent since last asked: its id.
fn fetched(script: &Script, command: &Command) -> CommandId {
    let sent = script.take_sent();
    sent.iter()
        .find(|(_, c)| c == command)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{command:?} in {sent:?}"))
}

#[test]
fn the_dms_list_loads_moves_and_comes_back_after_a_reconnect() {
    let (mut e, script) = signed_in();
    assert_eq!(
        e.handle(
            conversation(ConversationIntent::OpenDm {
                people: vec![ada()],
            }),
            at(1)
        ),
        Outcome::Refused(Refusal::Invalid(limits::ONE_PERSON.into())),
        "only the person"
    );
    let Outcome::Sent(fetch) = e.handle(conversation(ConversationIntent::FetchDms), at(1)) else {
        panic!("sent")
    };
    let list = Command::Conversation(ConversationCommand::FetchDms(DmQuery::default()));
    assert_eq!(sent_one(&script), (fetch, list.clone()));
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Dms], "loading");
    script.say(Event::Reply(
        fetch,
        answer(ConversationReply::Dms(DmPage {
            dms: vec![dm("with-mei", &["mei"], 30)],
            more: true,
        })),
    ));
    let topics = e.poll(at(2)).topics;
    assert!(
        topics.contains(&Topic::Dms) && topics.contains(&Topic::Presence),
        "{topics:?}"
    );
    // The names in the list, and the presence of each 1:1 DM's person.
    let asked: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert!(asked.contains(&profiles(vec![id("mei")])), "{asked:?}");
    assert!(
        asked.contains(&subscribe_presence(vec![id("mei")])),
        "{asked:?}"
    );
    // The next page goes after the last one.
    let Outcome::Sent(more) = e.handle(conversation(ConversationIntent::FetchMoreDms), at(3))
    else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Conversation(ConversationCommand::FetchDms(DmQuery {
            after: Some((ch("with-mei"), 30)),
            ..DmQuery::default()
        }))
    );
    assert_eq!(
        e.handle(conversation(ConversationIntent::FetchMoreDms), at(3)),
        Outcome::Unchanged,
        "one at a time"
    );
    e.poll(at(3));
    script.say(Event::Reply(
        more,
        answer(ConversationReply::Dms(DmPage {
            dms: vec![dm("with-lin", &["lin"], 20)],
            more: false,
        })),
    ));
    let topics = e.poll(at(3)).topics;
    assert!(topics.contains(&Topic::Dms), "{topics:?}");
    script.take_sent();

    // Opened: in the list once answered.
    let Outcome::Sent(open) = e.handle(
        conversation(ConversationIntent::OpenDm {
            people: vec![id("priya"), ada()],
        }),
        at(4),
    ) else {
        panic!("sent")
    };
    sent_one(&script);
    e.poll(at(4));
    script.say(Event::Reply(
        open,
        answer(ConversationReply::Dm(dm("with-priya", &["priya"], 40))),
    ));
    let topics = e.poll(at(5)).topics;
    assert!(topics.contains(&Topic::Dms), "{topics:?}");
    assert_eq!(dms(&e), [ch("with-priya"), ch("with-mei"), ch("with-lin")]);
    // Newest first.
    let asked: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    let set = subscribe_presence(vec![id("priya"), id("mei"), id("lin")]);
    assert!(asked.contains(&set), "{asked:?}");

    // A message in a DM the list hasn't got: its first page again.
    script.say(Event::Pushed(Push::ChannelHeadAdvanced(ChannelHead {
        workspace_id: None,
        ..head("new-dm", 1)
    })));
    let topics = e.poll(at(6)).topics;
    assert!(topics.contains(&Topic::Dms), "loading: {topics:?}");
    fetched(&script, &list);

    // A reconnect: the first page again; signing out forgets them.
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(7));
    fetched(&script, &list);
    e.handle(Intent::SignOut, at(8));
    let topics = e.poll(at(8)).topics;
    assert!(topics.contains(&Topic::Dms), "{topics:?}");
    assert!(dms(&e).is_empty());
}

#[test]
fn groups_are_checked_and_leaving_takes_one_off() {
    let (mut e, script) = signed_in();
    let Outcome::Sent(fetch) = e.handle(conversation(ConversationIntent::FetchDms), at(1)) else {
        panic!("sent")
    };
    script.take_sent();
    script.say(Event::Reply(
        fetch,
        answer(ConversationReply::Dms(DmPage {
            dms: vec![dm("group", &["mei", "priya"], 30)],
            more: false,
        })),
    ));
    e.poll(at(1));
    // Their names; a group's people show as faces, without presence.
    let mut both = vec![id("mei"), id("priya")];
    both.sort();
    assert_eq!(sent_one(&script).1, profiles(both));
    assert_eq!(
        e.handle(
            conversation(ConversationIntent::AddToGroupDm {
                channel: ch("group"),
                people: vec![ada()],
            }),
            at(2)
        ),
        Outcome::Refused(Refusal::Invalid(limits::NOBODY_TO_ADD.into()))
    );
    let crowd: Vec<PersonId> = (0..9).map(|n| id(&format!("p{n}"))).collect();
    assert_eq!(
        e.handle(
            conversation(ConversationIntent::AddToGroupDm {
                channel: ch("group"),
                people: crowd,
            }),
            at(2)
        ),
        Outcome::Refused(Refusal::Invalid(limits::TOO_MANY_PEOPLE.into())),
        "eleven in all"
    );
    assert_eq!(
        e.handle(
            conversation(ConversationIntent::RenameGroupDm {
                channel: ch("group"),
                name: "x".repeat(limits::GROUP_NAME_MAX + 1),
            }),
            at(2)
        ),
        Outcome::Refused(Refusal::Invalid(limits::GROUP_NAME_TOO_LONG.into()))
    );
    assert!(script.take_sent().is_empty());
    let Outcome::Sent(leave) = e.handle(
        conversation(ConversationIntent::LeaveGroupDm {
            channel: ch("group"),
        }),
        at(3),
    ) else {
        panic!("sent")
    };
    sent_one(&script);
    e.poll(at(3));
    script.say(Event::Reply(
        leave,
        answer(ConversationReply::LeftDm {
            channel: ch("group"),
        }),
    ));
    assert_eq!(e.poll(at(4)).topics, [Topic::Outbox, Topic::Dms]);
    assert!(dms(&e).is_empty());
    // Renamed elsewhere, after leaving here: it comes back as it is.
    let mut renamed = dm("group", &["mei"], 50);
    renamed.group = true;
    script.say(Event::Pushed(Push::DmUpdated(renamed)));
    assert_eq!(e.poll(at(5)).topics, [Topic::Dms]);
    script.say(Event::Pushed(Push::DmLeft {
        channel: ch("group"),
    }));
    assert_eq!(e.poll(at(6)).topics, [Topic::Dms]);
}

fn thread(name: &str) -> Thread {
    Thread {
        id: ch(name),
        channel: ch("general"),
        root: Some(id(&format!("root-{name}"))),
        workspace: Some(team()),
        created_by: Some(ada()),
        created_at_ms: 1,
        following: true,
    }
}

#[test]
fn the_threads_inbox_drops_an_unfollowed_thread_and_refetches_a_new_one() {
    let (mut e, script) = signed_in();
    let Outcome::Sent(fetch) = e.handle(
        conversation(ConversationIntent::FetchFollowedThreads {
            workspace: Some(team()),
        }),
        at(1),
    ) else {
        panic!("sent")
    };
    let inbox = Command::Conversation(ConversationCommand::FetchFollowedThreads(ThreadsQuery {
        workspace: Some(team()),
        ..ThreadsQuery::default()
    }));
    assert_eq!(sent_one(&script), (fetch, inbox.clone()));
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Threads]);
    script.say(Event::Reply(
        fetch,
        answer(ConversationReply::FollowedThreads(FollowedThreads {
            threads: vec![FollowedThread {
                thread: thread("lunch"),
                reply_count: 2,
                last_reply_at_ms: 9,
                recent_authors: Vec::new(),
                last_message_seq: 3,
                last_read_seq: 1,
                unread: true,
                activity_ms: 9,
                root: None,
            }],
            more: false,
            unread_count: 1,
        })),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Threads]);
    assert_eq!(e.threads().unread_count(), 1);

    // Unfollowed on another device: off the inbox.
    script.say(Event::Pushed(Push::ThreadFollowing(ThreadFollowing {
        thread: ch("lunch"),
        following: false,
    })));
    assert_eq!(e.poll(at(3)).topics, [Topic::Threads]);
    assert!(e.threads().inbox().is_empty());
    assert_eq!(e.threads().unread_count(), 0);

    // A thread started here: known by its root; the inbox fetched again.
    let Outcome::Sent(create) = e.handle(
        conversation(ConversationIntent::CreateThread {
            channel: ch("general"),
            message: id("root-plan"),
        }),
        at(4),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Conversation(ConversationCommand::CreateThread {
            channel: ch("general"),
            message: id("root-plan"),
        })
    );
    e.poll(at(4));
    script.say(Event::Reply(
        create,
        answer(ConversationReply::Thread(thread("plan"))),
    ));
    assert_eq!(e.poll(at(5)).topics, [Topic::Outbox, Topic::Threads]);
    assert_eq!(
        e.threads().under(id("root-plan")).map(|t| t.id),
        Some(ch("plan"))
    );
    fetched(&script, &inbox);
}

fn post(name: &str, activity_ms: i64) -> ForumPost {
    ForumPost {
        thread: Thread {
            channel: ch("ideas"),
            root: None,
            ..thread(name)
        },
        title: name.into(),
        tags: Vec::new(),
        pinned_at_ms: None,
        reply_count: 0,
        last_activity_ms: activity_ms,
        votes: 0,
        recent_authors: Vec::new(),
        last_message_seq: 1,
        first: None,
    }
}

#[test]
fn a_forum_loads_takes_new_posts_and_is_forgotten_when_archived() {
    let (mut e, script) = signed_in();
    let query = ForumQuery::first(ch("ideas"));
    let Outcome::Sent(fetch) = e.handle(
        conversation(ConversationIntent::FetchForumPosts {
            query: query.clone(),
        }),
        at(1),
    ) else {
        panic!("sent")
    };
    let first = Command::Conversation(ConversationCommand::FetchForumPosts(query));
    assert_eq!(sent_one(&script), (fetch, first.clone()));
    assert_eq!(
        e.poll(at(1)).topics,
        [Topic::Outbox, Topic::Forum(ch("ideas"))]
    );
    let bug = ForumTag {
        id: id("bug"),
        channel: ch("ideas"),
        name: "Bug".into(),
        emoji: String::new(),
        position: 0,
    };
    script.say(Event::Reply(
        fetch,
        answer(ConversationReply::ForumPosts(ForumPage {
            posts: vec![post("dark-mode", 10)],
            tags: vec![bug],
            next: None,
        })),
    ));
    assert_eq!(
        e.poll(at(2)).topics,
        [Topic::Outbox, Topic::Forum(ch("ideas"))]
    );
    script.say(Event::Pushed(Push::ForumPostCreated(Box::new(post(
        "offline", 20,
    )))));
    assert_eq!(e.poll(at(3)).topics, [Topic::Forum(ch("ideas"))]);
    let titles: Vec<&str> = e
        .forums()
        .posts(ch("ideas"))
        .iter()
        .map(|p| p.title.as_str())
        .collect();
    assert_eq!(titles, ["offline", "dark-mode"]);
    // Tags checked here first.
    assert_eq!(
        e.handle(
            conversation(ConversationIntent::SetForumTags {
                forum: ch("ideas"),
                tags: vec![kizuna_client_core::backend::TagDraft {
                    id: None,
                    name: " ".into(),
                    emoji: String::new(),
                }],
            }),
            at(4)
        ),
        Outcome::Refused(Refusal::Invalid(limits::NO_TAG_NAME.into()))
    );
    script.say(Event::Pushed(Push::ForumTagsUpdated(ForumTags {
        forum: ch("ideas"),
        tags: Vec::new(),
    })));
    assert_eq!(e.poll(at(4)).topics, [Topic::Forum(ch("ideas"))]);
    assert!(e.forums().tags(ch("ideas")).is_empty());

    // A reconnect: the first page again.
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(5));
    fetched(&script, &first);
    // Archived: forgotten.
    script.say(Event::Pushed(Push::ChannelArchived(ChannelGone {
        workspace: team(),
        channel: ch("ideas"),
    })));
    let topics = e.poll(at(6)).topics;
    assert!(topics.contains(&Topic::Forum(ch("ideas"))), "{topics:?}");
    assert!(e.forums().forums().next().is_none());
}
